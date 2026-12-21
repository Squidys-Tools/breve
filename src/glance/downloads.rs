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
