//! The state files, the ledge's and the stash's: where they live, and the writers that keep
//! them up to date.
//!
//! The format (one absolute path per line) belongs to `ledge`; this module only owns
//! the files. Writes go to a temp sibling renamed over the real file, and happen on a
//! thread of their own so a slow disk never stalls the UI thread.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::log::LogErr;
use model::ledge::{self, Ledge};

/// One saved list, ready at startup: the files as they were saved, and the writer that keeps
/// the file in step. `writer` is `None` when persistence is off.
pub struct Persistence {
    pub ledge: Ledge,
    pub writer: Option<Writer>,
}

/// Resolve the state files, read the ledge and the stash back, and start their writers.
/// `breve_state` is the `BREVE_STATE` switch: a path, or empty to turn saving off.
pub fn start(breve_state: Option<&OsStr>) -> (Persistence, Persistence) {
    let ledge = resolve(
        breve_state,
        crate::os::data_home(|name| std::env::var_os(name)).as_deref(),
    );
    // The clipboard's history and the snippets are in the same folder.
    #[cfg(target_os = "linux")]
    if breve_state.is_none()
        && let Some(folder) = ledge.as_deref().and_then(Path::parent)
    {
        crate::os::keep_private(folder).log_err();
    }
    let stash = ledge.as_deref().map(stash_path);
    let open = |path: Option<PathBuf>| Persistence {
        ledge: path.as_deref().map(load).unwrap_or_default(),
        writer: path.map(Writer::spawn),
    };
    (open(ledge), open(stash))
}

/// The stash's file, beside the ledge's: `basket.txt` next to the default `shelf.txt` (both
/// saved under their first names), else the `BREVE_STATE` file's name with a `.basket` extension.
fn stash_path(ledge: &Path) -> PathBuf {
    if ledge.file_name() == Some(OsStr::new("shelf.txt")) {
        ledge.with_file_name("basket.txt")
    } else {
        ledge.with_extension("basket")
    }
}

/// Where the ledge lives between runs: `BREVE_STATE` when set (an empty value turns
/// saving off, for scripted runs), else `breve\shelf.txt` in the user's data folder.
fn resolve(breve_state: Option<&OsStr>, data_home: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = breve_state {
        return (!path.is_empty()).then_some(PathBuf::from(path));
    }
    Some(data_home?.join("breve").join("shelf.txt"))
}

/// Read the state file back into a ledge. No file, an unreadable file or pure noise are
/// all just an empty ledge. The listed files are not looked at: asking the disk can stall
/// on a dead share, so chips come back `Unknown` and the island settles them once it is
/// up (`Island::settle_restored`).
pub fn load(path: &Path) -> Ledge {
    let mut ledge = Ledge::default();
    match std::fs::read_to_string(path) {
        Ok(text) => {
            ledge.add(ledge::parse(&text));
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => eprintln!("breve: could not read the ledge state: {err}"),
    }
    ledge
}

/// The writer half: `send` a serialized ledge and it lands on disk, in send order.
/// Each send replaces the whole file, so the last one always wins.
pub struct Writer {
    tx: Option<std::sync::mpsc::Sender<String>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Writer {
    /// Start the writer thread for `path`.
    pub fn spawn(path: PathBuf) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let thread = std::thread::Builder::new()
            .name("breve-state".into())
            .spawn(move || {
                while let Ok(text) = rx.recv() {
                    if let Err(err) = write_file(&path, &text) {
                        eprintln!("breve: could not save the ledge: {err}");
                    }
                }
            });
        match thread {
            Ok(thread) => Self {
                tx: Some(tx),
                thread: Some(thread),
            },
            Err(err) => {
                eprintln!("breve: could not start the ledge saver: {err}");
                Self {
                    tx: None,
                    thread: None,
                }
            }
        }
    }

    /// Queue the ledge's text to replace the state file. Cheap: the disk hit is the
    /// writer thread's problem, never the caller's.
    pub fn send(&self, text: String) {
        if let Some(tx) = &self.tx {
            tx.send(text).log_err();
        }
    }

    /// Flush whatever was queued and stop the thread. For shutdown: the receiver drains
    /// every send before it reports the channel dead, so nothing in flight is lost.
    pub fn drain(mut self) {
        drop(self.tx.take());
        if let Some(thread) = self.thread.take() {
            thread.join().log_err();
        }
    }
}

/// Replace `path` with `text` through a temp file renamed over it: a kill mid-write can
/// strand the `.tmp`, never leave half a state file.
fn write_file(path: &Path, text: &str) -> std::io::Result<()> {
    // A bare filename's parent is the empty path, which needs no directory made.
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::MissingOk;
    use model::test_paths::host;

    /// A scratch directory under %TEMP%, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("breve-test-{}-{tag}", std::process::id()));
            std::fs::remove_dir_all(&dir).missing_ok().log_err();
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }

        fn file(&self, name: &str) -> PathBuf {
            let path = self.path(name);
            std::fs::write(&path, "breve test").unwrap();
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).missing_ok().log_err();
        }
    }

    #[test]
    fn round_trip_keeps_order() {
        let scratch = Scratch::new("roundtrip");
        let a = scratch.file("a.txt");
        let b = scratch.file("b.txt");
        let c = scratch.file("c.txt");

        let mut ledge = Ledge::default();
        ledge.add([a, c, b]);
        let file = scratch.path("nested\\shelf.txt");
        write_file(&file, &ledge::serialize(ledge.items())).unwrap();

        let back = load(&file);
        assert_eq!(back.items(), ledge.items());
    }

    #[test]
    fn load_does_not_look_at_the_files_it_lists() {
        // Startup must not wait on the disk: gone files are pruned later, off the UI thread.
        let scratch = Scratch::new("untouched");
        let file = scratch.path("shelf.txt");
        let gone = host(&format!(r"C:\definitely\not\there-{}", std::process::id()));
        std::fs::write(&file, format!("{}\n", gone.display())).unwrap();

        let back = load(&file);
        assert_eq!(back.len(), 1);
        assert_eq!(back.items()[0].path, gone);
        assert_eq!(back.items()[0].kind, ledge::Kind::Unknown);
    }

    #[test]
    fn load_returns_an_empty_ledge_for_missing_or_corrupt_files() {
        let scratch = Scratch::new("corrupt");
        assert!(load(&scratch.path("shelf.txt")).is_empty());

        let file = scratch.path("shelf.txt");
        std::fs::write(&file, "%%%@\n\tgarbage\t\nrelative\\path\n").unwrap();
        assert!(load(&file).is_empty());
    }

    #[test]
    fn write_file_creates_its_directory_and_overwrites() {
        let scratch = Scratch::new("write");
        let file = scratch.path("deep\\deeper\\shelf.txt");
        write_file(&file, "C:\\a.txt\n").unwrap();
        write_file(&file, "C:\\b.txt\n").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "C:\\b.txt\n");
        assert!(!file.with_extension("tmp").exists());
    }

    #[test]
    fn writer_saves_in_order_and_drain_flushes() {
        let scratch = Scratch::new("writer");
        let file = scratch.path("shelf.txt");
        let writer = Writer::spawn(file.clone());
        writer.send("C:\\a.txt\n".into());
        writer.send("C:\\b.txt\n".into());
        // No sleep: drain joins the thread, which only exits after the queue is empty.
        writer.drain();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "C:\\b.txt\n");
    }

    #[test]
    fn resolve_prefers_the_override_and_honours_empty() {
        let local = host(r"C:\Users\me\AppData\Local");
        let local = local.as_path();
        let override_ = host(r"D:\scratch\state.txt");
        assert_eq!(
            resolve(Some(override_.as_os_str()), Some(local)),
            Some(override_.clone())
        );
        assert_eq!(resolve(Some(OsStr::new("")), Some(local)), None);
        assert_eq!(
            resolve(None, Some(local)),
            Some(local.join("breve").join("shelf.txt"))
        );
        assert_eq!(resolve(None, None), None);
    }

    #[test]
    fn the_stash_saves_beside_the_ledge() {
        assert_eq!(
            stash_path(&host(r"C:\Users\me\AppData\Local\breve\shelf.txt")),
            host(r"C:\Users\me\AppData\Local\breve\basket.txt")
        );
        assert_eq!(
            stash_path(&host(r"D:\scratch\ledge.state")),
            host(r"D:\scratch\ledge.basket")
        );
    }
}
