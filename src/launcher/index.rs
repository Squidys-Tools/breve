//! The launcher's app index: the disk cache read once at startup, then the shell's AppsFolder
//! whenever a refresh finds it changed. No timers or polling; refreshing is explicit.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::log::LogErr;
use crate::win32;
use model::launcher::{Entry, Kind};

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
                if same_entries(&current, &listed) {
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
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(err) => {
            eprintln!("breve: could not read the launcher's app index: {err}");
            return Vec::new();
        }
    };
    match serde_json::from_slice(&bytes) {
        Ok(entries) => entries,
        Err(err) => {
            eprintln!("breve: could not parse the launcher's app index: {err}");
            Vec::new()
        }
    }
}

/// Through a temp file renamed over the real one, so a kill never leaves half the index.
fn write_cache(file: &Path, entries: &[Entry]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_vec(entries).map_err(std::io::Error::other)?;
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, file)
}

fn same_entries(a: &[Entry], b: &[Entry]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut a: Vec<_> = a.iter().map(entry_key).collect();
    let mut b: Vec<_> = b.iter().map(entry_key).collect();
    a.sort();
    b.sort();
    a == b
}

fn entry_key(entry: &Entry) -> (&str, &str, u8, Option<&Path>) {
    (
        entry.id.as_str(),
        entry.name.as_str(),
        kind_rank(entry.kind),
        entry.path.as_deref(),
    )
}

fn kind_rank(kind: Kind) -> u8 {
    match kind {
        Kind::App => 0,
        Kind::Command => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str) -> Entry {
        Entry {
            id: id.into(),
            name: name.into(),
            kind: Kind::App,
            path: Some(PathBuf::from(format!(r"C:\apps\{id}.exe"))),
        }
    }

    #[test]
    fn the_same_entries_compare_equal_in_any_order() {
        let a = [entry("a", "A"), entry("b", "B")];
        let b = [entry("b", "B"), entry("a", "A")];
        assert!(same_entries(&a, &b));
    }

    #[test]
    fn any_field_change_is_a_change() {
        let before = [entry("a", "A")];
        let mut renamed = before.clone();
        renamed[0].name = "Renamed".into();
        let mut missing_path = before.clone();
        missing_path[0].path = None;
        let mut command = before.clone();
        command[0].kind = Kind::Command;
        assert!(!same_entries(&before, &renamed));
        assert!(!same_entries(&before, &missing_path));
        assert!(!same_entries(&before, &command));
        assert!(!same_entries(
            &before,
            &[before[0].clone(), entry("b", "B")]
        ));
    }
}
