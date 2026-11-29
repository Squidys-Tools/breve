//! Running a zip or an extraction: on a thread of its own, with its progress in the Live
//! Activities once it takes a moment (clicking it cancels), and its failure on screen. Quitting
//! cancels every job and waits, a moment at most, for each to delete what it half-made.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use gpui::Context;

use super::Watch;
use crate::activity::{self, Event};
use crate::island::chip::on_thread;
use crate::log;
use crate::log::LogErr;
use model::activity::{Activity, Key};
use model::archive::Verb;

/// How long quitting waits for the jobs to stop and clean up.
const QUIT_WAIT: Duration = Duration::from_secs(3);

static NEXT: AtomicU64 = AtomicU64::new(1);
/// The running jobs, by id, with the flag that cancels each.
static RUNNING: Mutex<Vec<(u64, Arc<AtomicBool>)>> = Mutex::new(Vec::new());
static ENDED: Condvar = Condvar::new();

/// Run `job`, which makes a zip or a folder, on a worker thread and hand what it made to `done`.
/// A failed or cancelled job has deleted what it half-made, and `done` never runs.
pub(crate) fn run<T: 'static>(
    verb: Verb,
    name: String,
    job: impl FnOnce(&mut Watch) -> io::Result<PathBuf> + Send + 'static,
    cx: &mut Context<T>,
    done: impl FnOnce(&mut T, PathBuf, &mut Context<T>) + 'static,
) {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    match RUNNING.lock() {
        Ok(mut running) => running.push((id, cancel.clone())),
        Err(_) => return log("archive: the job list is poisoned"),
    }
    let (tx, rx) = async_channel::bounded(1);
    let shown = name.clone();
    if !on_thread("topsy-archive", move || {
        let made = work(Key::Archive(id), verb, shown, &cancel, job);
        end(id);
        tx.send_blocking(made).log_err();
    }) {
        return end(id);
    }
    cx.spawn(async move |this, cx| {
        let Ok(made) = rx.recv().await else {
            return;
        };
        this.update(cx, |this, cx| match made {
            Ok(path) => {
                log(&format!("{verb:?} {name}: {}", path.display()));
                done(this, path, cx);
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {
                log(&format!("{verb:?} cancelled {name}"));
            }
            Err(err) => {
                log(&format!("{verb:?} failed {name}: {err}"));
                eprintln!("topsy: {} {name}: {err}", verb.failure());
            }
        })
        .ok();
    })
    .detach();
}

/// The job itself, telling the activities how far it is and how it ended. A cancelled one just
/// goes: it was asked to.
fn work(
    key: Key,
    verb: Verb,
    name: String,
    cancel: &AtomicBool,
    job: impl FnOnce(&mut Watch) -> io::Result<PathBuf>,
) -> io::Result<PathBuf> {
    let mut told = false;
    let made = {
        let mut tell = |percent| {
            told = true;
            let name = name.clone();
            let running = Activity::Archiving {
                verb,
                name,
                percent,
            };
            activity::tell(Event::Set(key.clone(), running));
        };
        job(&mut Watch::new(cancel, &mut tell))
    };
    if made.is_err() && !cancel.load(Ordering::Relaxed) {
        activity::tell(Event::Set(key, Activity::ArchiveFailed { verb, name }));
    } else if told {
        activity::tell(Event::Remove(key));
    }
    made
}

fn end(id: u64) {
    if let Ok(mut running) = RUNNING.lock() {
        running.retain(|(job, _)| *job != id);
    }
    ENDED.notify_all();
}

/// Stop the job `id`, if it still runs.
pub(crate) fn cancel(id: u64) {
    if let Ok(running) = RUNNING.lock()
        && let Some((_, cancel)) = running.iter().find(|(job, _)| *job == id)
    {
        log(&format!("archive {id} cancelled"));
        cancel.store(true, Ordering::Relaxed);
    }
}

/// Cancel every job and wait for them to clean up, for [`QUIT_WAIT`] at most: quitting must not
/// hang on a slow disk.
pub(crate) fn stop_all() {
    let Ok(running) = RUNNING.lock() else {
        return;
    };
    if running.is_empty() {
        return;
    }
    for (_, cancel) in running.iter() {
        cancel.store(true, Ordering::Relaxed);
    }
    match ENDED.wait_timeout_while(running, QUIT_WAIT, |running| !running.is_empty()) {
        Ok((left, waited)) if waited.timed_out() => {
            log(&format!(
                "archive: quit with {} job(s) still cleaning up",
                left.len()
            ));
        }
        Ok(_) => log("archive: every job stopped for quitting"),
        Err(_) => log("archive: the job list is poisoned"),
    }
}
