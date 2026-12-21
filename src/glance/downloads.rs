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
    use std::os::windows::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;

    const CHUNK: usize = 64 * 1024;
    const CHUNKS: usize = 150;
    static SENT: AtomicUsize = AtomicUsize::new(0);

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
                    let head = String::from_utf8_lossy(&request);
                    if !head.starts_with("GET /big.iso") {
                        stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").ok();
                        return;
                    }
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"big.iso\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        CHUNK * CHUNKS
                    );
                    SENT.store(0, Ordering::Relaxed);
                    stream.write_all(header.as_bytes()).ok();
                    for _ in 0..CHUNKS {
                        if stream.write_all(&[7u8; CHUNK]).is_err() {
                            return;
                        }
                        stream.flush().ok();
                        SENT.fetch_add(CHUNK, Ordering::Relaxed);
                        std::thread::sleep(Duration::from_millis(100));
                    }
                });
            }
        });
        port
    }

    fn run(tag: &str, exe: &str, port: u16) -> String {
        if !std::path::Path::new(exe).exists() {
            return format!("[{tag}] no {exe}");
        }
        let root = std::env::temp_dir().join(format!("breve-probe-{tag}-{}", std::process::id()));
        let dir = root.join("dl");
        let profile = root.join("profile");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(profile.join("Default")).unwrap();
        let prefs = format!(
            r#"{{"download":{{"default_directory":{:?},"prompt_for_download":false,"directory_upgrade":true}},"safebrowsing":{{"enabled":false}}}}"#,
            dir.display().to_string()
        );
        std::fs::write(profile.join("Default").join("Preferences"), prefs).unwrap();
        let (events, heard) = async_channel::unbounded();
        watch_in(dir.clone(), events);
        let old = Arc::new(Mutex::new((Vec::new(), Vec::new())));
        let seen = old.clone();
        let at = dir.clone();
        let mut downloads = Downloads::default();
        folder::watch(dir.clone(), move |change| {
            let mut seen = seen.lock().unwrap();
            let size = |name: &str| std::fs::metadata(at.join(name)).map_or(0, |m| m.len());
            let line = match &change {
                model::browser_download::Change::Added(n) => format!("+{n}@{}", size(n)),
                model::browser_download::Change::Removed(n) => format!("-{n}"),
                model::browser_download::Change::Modified(n) => format!("~{n}@{}", size(n)),
                model::browser_download::Change::Renamed { from, to } => format!("{from}>{to}"),
            };
            seen.0.push(line);
            if let Some(Update::Running { partial, .. }) = downloads.change(change, Instant::now())
            {
                let bytes = size(&partial);
                seen.1.push(bytes);
            }
        });
        std::thread::sleep(Duration::from_millis(300));
        let child = std::process::Command::new(exe)
            .arg(format!("--user-data-dir={}", profile.display()))
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-features=DownloadBubble,DownloadBubbleV2",
            ])
            .arg(format!("http://127.0.0.1:{port}/big.iso"))
            .spawn();
        let Ok(mut child) = child else {
            return format!("[{tag}] could not start");
        };
        let mut samples = Vec::new();
        for _ in 0..36 {
            std::thread::sleep(Duration::from_millis(500));
            let Some(file) = std::fs::read_dir(&dir).ok().and_then(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .find(|n| n.ends_with(".crdownload") || n.ends_with(".part"))
            }) else {
                continue;
            };
            let path = dir.join(&file);
            let stat = std::fs::metadata(&path).map_or_else(
                |e| format!("E{:?}", e.raw_os_error()),
                |m| m.len().to_string(),
            );
            let attrs = std::fs::OpenOptions::new()
                .access_mode(0x80)
                .share_mode(7)
                .custom_flags(0x0200_0000)
                .open(&path)
                .and_then(|f| f.metadata())
                .map_or_else(
                    |e| format!("E{:?}", e.raw_os_error()),
                    |m| m.len().to_string(),
                );
            let listing = std::fs::read_dir(&dir)
                .ok()
                .and_then(|d| {
                    d.flatten()
                        .find(|e| e.file_name().to_string_lossy() == file)
                })
                .and_then(|e| e.metadata().ok())
                .map_or(0, |m| m.len());
            samples.push(format!(
                "sent {} stat {stat} attrs {attrs} dir {listing}",
                SENT.load(Ordering::Relaxed)
            ));
        }
        std::thread::sleep(Duration::from_secs(4));
        child.kill().ok();
        let mut reports = Vec::new();
        while let Ok(event) = heard.try_recv() {
            match event {
                Event::Set(_, Glance::Downloading { bytes, .. }) => reports.push(bytes.to_string()),
                Event::Set(_, Glance::Downloaded { name, .. }) => {
                    reports.push(format!("done {name}"))
                }
                Event::Set(..) | Event::Remove(_) | Event::Battery { .. } => {}
            }
        }
        let (raw, old) = old.lock().unwrap().clone();
        let files: Vec<String> = std::fs::read_dir(&dir)
            .map(|d| {
                d.flatten()
                    .map(|e| {
                        format!(
                            "{}={}",
                            e.file_name().to_string_lossy(),
                            e.metadata().map_or(0, |m| m.len())
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let raw: Vec<String> = raw.into_iter().take(12).collect();
        let samples: Vec<String> = samples.into_iter().step_by(3).collect();
        format!(
            "[{tag}] files {files:?}; samples {samples:?}; old way {old:?}; new way {reports:?}; raw {raw:?}"
        )
    }

    #[test]
    fn probe_browser_download() {
        let port = serve();
        let chrome = run(
            "chrome",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            port,
        );
        let edge = run(
            "edge",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            port,
        );
        let firefox = run(
            "firefox",
            r"C:\Program Files\Mozilla Firefox\firefox.exe",
            port,
        );
        panic!("PROBE windows: {chrome} || {edge} || {firefox}");
    }
}
