//! The launcher's app index: the disk cache read once at startup, then the shell's AppsFolder
//! whenever a refresh finds it changed. No timers or polling; refreshing is explicit.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::log::LogErr;
use crate::win32;
use model::launcher::{Entry, cache as stored};

static ENTRIES: OnceLock<Mutex<Arc<[Entry]>>> = OnceLock::new();
static LOADED: AtomicBool = AtomicBool::new(false);
static REFRESHING: AtomicBool = AtomicBool::new(false);

fn entries() -> &'static Mutex<Arc<[Entry]>> {
    ENTRIES.get_or_init(|| Mutex::new(Arc::from(Vec::<Entry>::new())))
}

/// The index as last read: from the disk cache at startup, then the shell's on each refresh.
pub(crate) fn current() -> Arc<[Entry]> {
    entries()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

/// Read the disk cache into memory (fast, call once at startup on the UI thread or a thread).
pub(crate) fn load() {
    if LOADED.swap(true, Ordering::Relaxed) {
        return;
    }
    let read = cache_file().as_deref().map(read_cache).unwrap_or_default();
    *entries().lock().unwrap_or_else(|err| err.into_inner()) = Arc::from(read);
}

/// Re-enumerate on a worker thread. When the result differs from [`current`], swap it in,
/// write the cache and send `()` on the returned channel; otherwise the channel just closes.
/// A call while a refresh runs does nothing.
pub(crate) fn refresh() -> async_channel::Receiver<()> {
    let (send, received) = async_channel::bounded(1);
    if REFRESHING
        .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return received;
    }
    let spawned = std::thread::Builder::new()
        .name("breve-launcher-index".into())
        .spawn(move || {
            let listed: Arc<[Entry]> = Arc::from(win32::apps::installed());
            let changed = {
                let mut current = entries().lock().unwrap_or_else(|err| err.into_inner());
                if stored::same(&current, &listed) {
                    false
                } else {
                    *current = listed;
                    true
                }
            };
            if changed {
                if let Some(file) = cache_file() {
                    let entries = current();
                    if let Err(err) = write_cache(&file, &entries) {
                        eprintln!("breve: could not save the launcher's app index: {err}");
                    }
                }
                send.send_blocking(()).log_err();
            }
            REFRESHING.store(false, Ordering::Relaxed);
        });
    if let Err(err) = spawned {
        REFRESHING.store(false, Ordering::Relaxed);
        eprintln!("breve: could not refresh the launcher's app index: {err}");
    }
    received
}

fn cache_file() -> Option<PathBuf> {
    super::cache::folder().map(|folder| folder.join("index.json"))
}

fn read_cache(file: &Path) -> Vec<Entry> {
    match std::fs::read_to_string(file) {
        Ok(text) => stored::index_from_json(&text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => {
            eprintln!("breve: could not read the launcher's app index: {err}");
            Vec::new()
        }
    }
}

/// Through a temp file renamed over the real one, so a kill never leaves half the index.
fn write_cache(file: &Path, entries: &[Entry]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, stored::index_to_json(entries))?;
    std::fs::rename(&tmp, file)
}
