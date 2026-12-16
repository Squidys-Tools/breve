//! The downloads folder and its changes, for the downloads glance: a thread blocks reading an
//! inotify descriptor and reports each change by file name. Nothing polls.

use std::ffi::{CString, OsStr};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::log::log;
use model::browser_download::Change;
use model::user_dirs::user_dir;

/// `XDG_DOWNLOAD_DIR` from `user-dirs.dirs`, else `~/Downloads`, if it is there.
pub fn downloads() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| Path::new(&home).join(".config"), PathBuf::from);
    let dir = std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|file| user_dir(&file, "DOWNLOAD", &home))
        .map_or_else(|| Path::new(&home).join("Downloads"), PathBuf::from);
    dir.is_dir().then_some(dir)
}

/// Report the files added, removed, renamed or written directly in `dir` (not below it).
pub fn watch(dir: PathBuf, report: impl FnMut(Change) + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("breve-folder".into())
        .spawn(move || {
            if let Err(why) = run(&dir, report) {
                log(&format!("not watching {}: {why}", dir.display()));
            }
        });
    if let Err(why) = spawned {
        log(&format!("no folder watch: {why}"));
    }
}

fn run(dir: &Path, mut report: impl FnMut(Change)) -> io::Result<()> {
    // SAFETY: no pointers; the descriptor is checked and then owned.
    let raw = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a descriptor just opened and owned by nothing else.
    let inotify = unsafe { OwnedFd::from_raw_fd(raw) };
    let path = CString::new(dir.as_os_str().as_bytes())?;
    let mask = libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_MODIFY
        | libc::IN_MOVED_FROM
        | libc::IN_MOVED_TO
        | libc::IN_ONLYDIR;
    // SAFETY: `path` is a valid C string for the call.
    if unsafe { libc::inotify_add_watch(inotify.as_raw_fd(), path.as_ptr(), mask) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // `inotify_event` is 4-aligned and its name is padded to keep the next one aligned.
    let mut buffer = vec![0u32; 16 * 1024];
    loop {
        // SAFETY: the buffer is writable for its whole length.
        let got = unsafe {
            libc::read(
                inotify.as_raw_fd(),
                buffer.as_mut_ptr().cast(),
                buffer.len() * 4,
            )
        };
        if got < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        let mut events = Vec::new();
        let bytes = buffer.as_ptr().cast::<u8>();
        let mut at = 0usize;
        let header = size_of::<libc::inotify_event>();
        while at + header <= got as usize {
            // SAFETY: the kernel wrote whole events up to `got`, each aligned as the buffer is.
            let event = unsafe { &*bytes.add(at).cast::<libc::inotify_event>() };
            // SAFETY: `len` bytes of NUL-padded name follow the header, inside `got`.
            let name =
                unsafe { std::slice::from_raw_parts(bytes.add(at + header), event.len as usize) };
            let name = name.split(|byte| *byte == 0).next().unwrap_or_default();
            events.push((
                event.mask,
                event.cookie,
                OsStr::from_bytes(name).to_string_lossy().into_owned(),
            ));
            at += header + event.len as usize;
        }
        for change in changes(events) {
            report(change);
        }
    }
}

/// inotify's events as changes: a move within the folder comes as a `MOVED_FROM` and a
/// `MOVED_TO` with one cookie, next to each other; either alone is a file moved out or in.
fn changes(events: Vec<(u32, u32, String)>) -> Vec<Change> {
    let mut out = Vec::new();
    let mut moved_from: Option<(u32, String)> = None;
    for (mask, cookie, name) in events {
        if let Some((from_cookie, from)) = moved_from.take() {
            if mask & libc::IN_MOVED_TO != 0 && cookie == from_cookie {
                out.push(Change::Renamed { from, to: name });
                continue;
            }
            out.push(Change::Removed(from));
        }
        if mask & libc::IN_MOVED_FROM != 0 {
            moved_from = Some((cookie, name));
        } else if mask & (libc::IN_CREATE | libc::IN_MOVED_TO) != 0 {
            out.push(Change::Added(name));
        } else if mask & libc::IN_DELETE != 0 {
            out.push(Change::Removed(name));
        } else if mask & libc::IN_MODIFY != 0 {
            out.push(Change::Modified(name));
        }
    }
    if let Some((_, from)) = moved_from {
        out.push(Change::Removed(from));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::changes;
    use model::browser_download::Change;

    #[test]
    fn a_move_inside_the_folder_is_a_rename_and_a_lone_half_is_a_file_moving_in_or_out() {
        let events = vec![
            (libc::IN_MOVED_FROM, 7, "a.part".to_string()),
            (libc::IN_MOVED_TO, 7, "a".to_string()),
            (libc::IN_MOVED_FROM, 8, "gone".to_string()),
            (libc::IN_MOVED_TO, 9, "came".to_string()),
            (libc::IN_MODIFY, 0, "b.part".to_string()),
            (libc::IN_MOVED_FROM, 10, "last".to_string()),
        ];
        assert_eq!(
            changes(events),
            vec![
                Change::Renamed {
                    from: "a.part".into(),
                    to: "a".into()
                },
                Change::Removed("gone".into()),
                Change::Added("came".into()),
                Change::Modified("b.part".into()),
                Change::Removed("last".into()),
            ]
        );
    }
}
