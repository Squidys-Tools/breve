//! Browser downloads, told from the Downloads folder's changes (`model::browser_download`). The
//! folder's thread sizes the files itself, and while any runs, a thread of its own sizes them
//! again each [`PROGRESS`], since a growing file's changes stop coming on Windows; it sleeps while
//! none runs. The disk is never asked from the UI thread.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::Event;
use crate::log::LogErr;
use crate::os::folder;
use model::browser_download::{Downloads, PROGRESS, Update};
use model::glance::{Glance, Key};

/// The downloads, and the sizing thread's wake-up when one starts.
type Shared = Arc<(Mutex<Downloads>, Condvar)>;

pub fn watch(events: async_channel::Sender<Event>) {
    let Some(dir) = folder::downloads() else {
        return crate::log("no Downloads folder: not watching downloads");
    };
    watch_in(dir, events);
}

fn watch_in(dir: PathBuf, events: async_channel::Sender<Event>) {
    let shared = Shared::default();
    let sizing = (shared.clone(), dir.clone(), events.clone());
    let spawned = std::thread::Builder::new()
        .name("breve-download-sizes".into())
        .spawn(move || size_running(sizing));
    if let Err(err) = spawned {
        crate::log(&format!("download sizes only on change: {err}"));
    }
    let at = dir.clone();
    folder::watch(dir, move |change| {
        let (downloads, started) = &*shared;
        let mut downloads = lock(downloads);
        let Some(update) = downloads.change(change, Instant::now()) else {
            return;
        };
        started.notify_one();
        if let Some(event) = event(&mut downloads, &at, update) {
            events.try_send(event).log_err();
        }
    });
}

fn size_running((shared, dir, events): (Shared, PathBuf, async_channel::Sender<Event>)) {
    let (downloads, started) = &*shared;
    loop {
        let idle = started.wait_while(lock(downloads), |downloads| {
            downloads.is_idle(Instant::now())
        });
        drop(idle.unwrap_or_else(PoisonError::into_inner));
        std::thread::sleep(PROGRESS);
        let mut downloads = lock(downloads);
        for update in downloads.due(Instant::now()) {
            if let Some(event) = event(&mut downloads, &dir, update) {
                events.try_send(event).log_err();
            }
        }
    }
}

fn lock(downloads: &Mutex<Downloads>) -> MutexGuard<'_, Downloads> {
    downloads.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What `update` shows, sizing the file it names; nothing if a running one didn't grow.
fn event(downloads: &mut Downloads, dir: &Path, update: Update) -> Option<Event> {
    let len = |name: &str| std::fs::metadata(dir.join(name)).map_or(0, |m| m.len());
    let done = |id, name: String| {
        let path = dir.join(&name);
        Event::Set(Key::Download(id), Glance::Downloaded { name, path })
    };
    Some(match update {
        Update::Running { id, name, partial } => {
            let bytes = len(&partial);
            if !downloads.sized(&partial, bytes, Instant::now()) {
                return None;
            }
            Event::Set(Key::Download(id), Glance::Downloading { name, bytes })
        }
        Update::Finished { id, name } => done(id, name),
        Update::Gone { id, name } if len(&name) > 0 => done(id, name),
        Update::Gone { id, .. } => Event::Remove(Key::Download(id)),
    })
}

#[cfg(test)]
#[cfg(windows)]
mod probe {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    use super::*;
    use model::browser_download::Change;

    const CHUNK: usize = 64 * 1024;

    fn serve() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                std::thread::spawn(move || {
                    let mut request = Vec::new();
                    let mut byte = [0u8; 1];
                    while !request.ends_with(b"\r\n\r\n")
                        && stream.read(&mut byte).unwrap_or(0) == 1
                    {
                        request.push(byte[0]);
                    }
                    if !String::from_utf8_lossy(&request).starts_with("GET /big.iso") {
                        stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").ok();
                        return;
                    }
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"big.iso\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        CHUNK * 240
                    );
                    stream.write_all(header.as_bytes()).ok();
                    for _ in 0..240 {
                        if stream.write_all(&[7u8; CHUNK]).is_err() {
                            return;
                        }
                        stream.flush().ok();
                        std::thread::sleep(Duration::from_millis(50));
                    }
                });
            }
        });
        port
    }

    fn cpu_ms() -> u64 {
        let (mut a, mut b, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        unsafe {
            GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user).unwrap()
        };
        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        (ticks(kernel) + ticks(user)) / 10_000
    }

    fn rate(stamps: &[Instant]) -> String {
        if stamps.len() < 2 {
            return format!("{} updates", stamps.len());
        }
        let gaps: Vec<f64> = stamps
            .windows(2)
            .map(|w| (w[1] - w[0]).as_secs_f64())
            .collect();
        let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
        let max = gaps.iter().cloned().fold(0.0, f64::max);
        format!(
            "{} updates in {:.1} s, mean gap {mean:.3} s, max gap {max:.3} s",
            stamps.len(),
            (stamps[stamps.len() - 1] - stamps[0]).as_secs_f64()
        )
    }

    fn setup(
        tag: &str,
    ) -> (
        std::path::PathBuf,
        std::path::PathBuf,
        async_channel::Receiver<Event>,
        Arc<Mutex<u32>>,
    ) {
        let root =
            std::env::temp_dir().join(format!("breve-probe250-{tag}-{}", std::process::id()));
        let dir = root.join("dl");
        let profile = root.join("profile");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(profile.join("Default")).unwrap();
        let prefs = format!(
            r#"{{"download":{{"default_directory":{:?},"prompt_for_download":false,"directory_upgrade":true}}}}"#,
            dir.display().to_string()
        );
        std::fs::write(profile.join("Default").join("Preferences"), prefs).unwrap();
        let (events, heard) = async_channel::unbounded();
        watch_in(dir.clone(), events);
        let raw = Arc::new(Mutex::new(0u32));
        let count = raw.clone();
        folder::watch(dir.clone(), move |change| {
            if let Change::Modified(_) = change {
                *count.lock().unwrap() += 1;
            }
        });
        (dir, profile, heard, raw)
    }

    fn drain(heard: &async_channel::Receiver<Event>, stamps: &mut Vec<Instant>, last: &mut u64) {
        while let Ok(event) = heard.try_recv() {
            if let Event::Set(_, Glance::Downloading { bytes, .. }) = event {
                stamps.push(Instant::now());
                *last = bytes;
            }
        }
    }

    fn browser(tag: &str, exe: &str, port: u16) -> String {
        let (_dir, profile, heard, _raw) = setup(tag);
        std::thread::sleep(Duration::from_millis(300));
        let mut child = std::process::Command::new(exe)
            .arg(format!("--user-data-dir={}", profile.display()))
            .args(["--no-first-run", "--no-default-browser-check"])
            .arg(format!("http://127.0.0.1:{port}/big.iso"))
            .spawn()
            .unwrap();
        let (mut stamps, mut last) = (Vec::new(), 0);
        let end = Instant::now() + Duration::from_secs(16);
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
            drain(&heard, &mut stamps, &mut last);
        }
        child.kill().ok();
        child.wait().ok();
        format!("[{tag}] {}; last {last} B", rate(&stamps))
    }

    fn plain() -> String {
        let (dir, _profile, heard, raw) = setup("file");
        std::thread::sleep(Duration::from_millis(300));
        let path = dir.join("big.iso.crdownload");
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(&[1; 2048]).unwrap();
        let (mut stamps, mut last) = (Vec::new(), 0);
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
            file.write_all(&[1; CHUNK]).unwrap();
            drain(&heard, &mut stamps, &mut last);
        }
        let growing = rate(&stamps);
        std::thread::sleep(Duration::from_secs(62));
        drain(&heard, &mut stamps, &mut last);
        let before = stamps.len();
        let (raw0, cpu0) = (*raw.lock().unwrap(), cpu_ms());
        std::thread::sleep(Duration::from_secs(10));
        drain(&heard, &mut stamps, &mut last);
        let stalled = format!(
            "stalled 10 s: {} updates, {} folder size changes, process CPU {} ms",
            stamps.len() - before,
            *raw.lock().unwrap() - raw0,
            cpu_ms() - cpu0
        );
        drop(file);
        std::fs::rename(&path, dir.join("big.iso")).unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let cpu0 = cpu_ms();
        std::thread::sleep(Duration::from_secs(10));
        let idle = format!("idle 10 s: process CPU {} ms", cpu_ms() - cpu0);
        format!("[file] {growing}; last {last} B; {stalled}; {idle}")
    }

    #[test]
    fn probe_250() {
        let port = serve();
        let chrome = browser(
            "chrome",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            port,
        );
        let edge = browser(
            "edge",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            port,
        );
        let file = plain();
        panic!("PROBE windows: {chrome} || {edge} || {file}");
    }
}
