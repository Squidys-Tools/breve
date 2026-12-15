//! What Cleaner needs of Linux: the folders its places hang from, and the trash, written as the
//! FreeDesktop Trash specification has it so a file manager can put things back.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{clock, data_home};
use model::cleaner::{Roots, System};

pub fn system() -> (System, Roots) {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let roots = Roots {
        home,
        local: PathBuf::new(),
        temp: PathBuf::new(),
    };
    (System::Linux, roots)
}

/// Move `path` into the user's trash, which sits on the same disk as the home folder: a file
/// somewhere else is refused rather than copied.
pub fn trash(path: &Path) -> io::Result<()> {
    let home = data_home(|name| std::env::var_os(name))
        .ok_or_else(|| io::Error::other("no data folder to keep a trash in"))?;
    move_into(&home.join("Trash"), path, &deleted(SystemTime::now()))
}

/// Put `path` into the trash folder `trash`, under a name nothing in it has.
fn move_into(trash: &Path, path: &Path, date: &str) -> io::Result<()> {
    let (files, infos) = (trash.join("files"), trash.join("info"));
    fs::create_dir_all(&files)?;
    fs::create_dir_all(&infos)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("nothing to trash"))?;
    for attempt in 1u32.. {
        let mut named = name.to_os_string();
        if attempt > 1 {
            named.push(format!(".{attempt}"));
        }
        let mut info = named.clone();
        info.push(".trashinfo");
        let written = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(infos.join(&info));
        let mut written = match written {
            Ok(written) => written,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        };
        written.write_all(trash_info(path, date).as_bytes())?;
        let moved = if files.join(&named).exists() {
            Err(io::Error::from(io::ErrorKind::AlreadyExists))
        } else {
            fs::rename(path, files.join(&named))
        };
        match moved {
            Ok(()) => return Ok(()),
            Err(err) => {
                fs::remove_file(infos.join(&info))?;
                if err.kind() == io::ErrorKind::AlreadyExists {
                    continue;
                }
                return Err(err);
            }
        }
    }
    Err(io::Error::other("no free name in the trash"))
}

/// `time` as the spec's `DeletionDate`: local, to the second.
fn deleted(time: SystemTime) -> String {
    match clock::local(time) {
        Some(at) => format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            at.year, at.month, at.day, at.hour, at.minute, at.second
        ),
        None => "1970-01-01T00:00:00".to_owned(),
    }
}

/// The `.trashinfo` file for `path`, which is where it goes back to.
fn trash_info(path: &Path, date: &str) -> String {
    let mut encoded = String::new();
    for &byte in path.as_os_str().as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    format!("[Trash Info]\nPath={encoded}\nDeletionDate={date}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_taken_in_the_trash_gets_a_number_and_both_have_their_info() {
        let dir = std::env::temp_dir().join(format!("breve-trash-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let (first, second) = (dir.join("a/cache"), dir.join("b/cache"));
        std::fs::write(&first, "one").unwrap();
        std::fs::write(&second, "two").unwrap();
        let trash = dir.join("Trash");
        move_into(&trash, &first, "2026-12-15T14:01:10").unwrap();
        move_into(&trash, &second, "2026-12-15T14:01:11").unwrap();
        assert!(!first.exists() && !second.exists());
        assert_eq!(
            std::fs::read_to_string(trash.join("files/cache")).unwrap(),
            "one"
        );
        assert_eq!(
            std::fs::read_to_string(trash.join("files/cache.2")).unwrap(),
            "two"
        );
        let info = std::fs::read_to_string(trash.join("info/cache.2.trashinfo")).unwrap();
        assert!(info.contains(&format!("Path={}", second.display())));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_info_names_where_it_came_from_with_odd_bytes_escaped() {
        let info = trash_info(
            Path::new("/home/ana/.cache/my cache/é"),
            "2026-12-15T14:01:10",
        );
        assert_eq!(
            info,
            "[Trash Info]\nPath=/home/ana/.cache/my%20cache/%C3%A9\nDeletionDate=2026-12-15T14:01:10\n"
        );
    }
}
