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
mod probe {
    use std::io::Write;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;

    /// Temporary: a browser-like download that keeps its file open and grows, sized the old way
    /// (only on folder changes) and the new way.
    fn run(tag: &str, chunk: usize, every: Duration, count: usize) -> String {
        let dir = std::env::temp_dir().join(format!("breve-probe-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (events, heard) = async_channel::unbounded();
        watch_in(dir.clone(), events);
        let old = Arc::new(Mutex::new((0u32, Vec::new())));
        let seen = old.clone();
        let at = dir.clone();
        let mut downloads = Downloads::default();
        folder::watch(dir.clone(), move |change| {
            let modified = matches!(change, model::browser_download::Change::Modified(_));
            let mut seen = seen.lock().unwrap();
            seen.0 += u32::from(modified);
            if let Some(Update::Running { partial, .. }) = downloads.change(change, Instant::now())
            {
                seen.1
                    .push(std::fs::metadata(at.join(partial)).map_or(0, |m| m.len()));
            }
        });
        std::thread::sleep(Duration::from_millis(300));
        let path = dir.join("big.iso.crdownload");
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(&[1; 2048]).unwrap();
        for _ in 0..count {
            std::thread::sleep(every);
            file.write_all(&vec![1; chunk]).unwrap();
        }
        std::thread::sleep(Duration::from_millis(2500));
        let total = file.metadata().unwrap().len();
        let mut reports = Vec::new();
        while let Ok(event) = heard.try_recv() {
            if let Event::Set(_, Glance::Downloading { bytes, .. }) = event {
                reports.push(bytes);
            }
        }
        let (modified, old) = old.lock().unwrap().clone();
        drop(file);
        std::fs::remove_dir_all(&dir).ok();
        format!(
            "[{tag}] file {total} B; {modified} size changes from the folder; old way showed \
             {old:?}; new way showed {reports:?}"
        )
    }

    #[test]
    fn probe_growing_download() {
        let fast = run("fast", 64 * 1024, Duration::from_millis(200), 25);
        let slow = run("slow", 8 * 1024, Duration::from_millis(250), 32);
        panic!("PROBE {}: {fast} || {slow}", std::env::consts::OS);
    }
}
