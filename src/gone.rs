//! Whether a parked file is gone for good. A share that is down, a drive that is unplugged and a
//! deleted file can all read as "not found", and only the last should cost the ledge its chip.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// Whether `path` was deleted or moved, as far as the disk can say. Asks the disk, so call it off
/// the UI thread.
pub(crate) fn is_gone(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|err| err.kind() == ErrorKind::NotFound)
        && is_volume_here(path)
}

/// The drive or share `path` starts with answers.
#[cfg(windows)]
fn is_volume_here(path: &Path) -> bool {
    path.ancestors().last().is_some_and(Path::exists)
}

/// Linux mounts drives and shares inside folders of the system's own disk. A path under one of
/// those whose nearest folder is still on that disk has nothing mounted on it.
#[cfg(target_os = "linux")]
fn is_volume_here(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    // GNOME's network shares, which come and go one folder down in a mount that stays.
    if path.starts_with("/run/user") {
        return false;
    }
    let disk = |path: &Path| fs::metadata(path).ok().map(|facts| facts.dev());
    let mounts = ["/run/media", "/media", "/mnt"].map(Path::new);
    match mounts.into_iter().find(|mounts| path.starts_with(mounts)) {
        Some(mounts) => {
            disk(mounts).is_some_and(|system| path.ancestors().find_map(disk) != Some(system))
        }
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_missing_from_a_disk_that_answers_is_gone() {
        let here = std::env::current_exe().unwrap();
        assert!(!is_gone(&here));
        assert!(is_gone(&here.with_file_name("breve-no-such-file")));
        #[cfg(windows)]
        let away = [r"Q:\a.txt"];
        #[cfg(target_os = "linux")]
        let away = ["/mnt/breve-no-such-drive/a.txt", "/run/user/0/gvfs/smb/a"];
        for path in away {
            assert!(!is_gone(Path::new(path)), "{path}");
        }
    }
}
