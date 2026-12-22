//! Files as the desktop knows them: the kind a name is, the icon its theme has for that kind, and
//! the picture one of its thumbnailers draws of a file.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use super::apps::{data_dirs, themed_icon};
use crate::log::{LogErr, MissingOk};
use model::launcher::mime::Mimes;
use model::launcher::thumbnailer::Thumbnailer;

fn mimes() -> &'static Mimes {
    static MIMES: OnceLock<Mimes> = OnceLock::new();
    MIMES.get_or_init(|| {
        let read = |name: &str| {
            (data_dirs().iter())
                .find_map(|dir| std::fs::read_to_string(dir.join("mime").join(name)).ok())
                .unwrap_or_default()
        };
        Mimes::parse(&read("globs2"), &read("generic-icons"))
    })
}

fn kind(path: &Path) -> Option<&'static str> {
    mimes().of(&path.file_name()?.to_string_lossy())
}

/// The same for files with the same icon.
pub(super) fn icon_key(path: &Path, is_folder: bool) -> String {
    match is_folder {
        true => "folder".to_owned(),
        false => kind(path).unwrap_or("file").to_owned(),
    }
}

/// The icon file for `path` in the desktop's theme.
pub(super) fn icon(path: &Path, is_folder: bool, size: u32) -> Option<PathBuf> {
    match is_folder {
        true => ["folder", "inode-directory"].map(str::to_owned).to_vec(),
        false => mimes().icons(kind(path)),
    }
    .iter()
    .find_map(|name| themed_icon(name, size))
}

fn thumbnailers() -> &'static [Thumbnailer] {
    static THUMBNAILERS: OnceLock<Vec<Thumbnailer>> = OnceLock::new();
    THUMBNAILERS.get_or_init(|| {
        (data_dirs().iter())
            .filter_map(|dir| std::fs::read_dir(dir.join("thumbnailers")).ok())
            .flat_map(|entries| entries.flatten())
            .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
            .filter_map(|text| Thumbnailer::parse(&text))
            .collect()
    })
}

/// A picture of the file drawn by one of the desktop's thumbnailers, as PNG bytes. None if it has
/// none for such a file.
pub(super) fn thumbnail(path: &Path, size: u32) -> Option<Vec<u8>> {
    let kind = kind(path)?;
    let thumbnailer = thumbnailers().iter().find(|found| found.draws(kind))?;
    let name = format!("breve-{}.png", uuid::Uuid::new_v4());
    let output = std::env::temp_dir().join(name);
    let uri = super::shell::file_uri(path);
    let words = thumbnailer.command(path.to_str()?, &uri, output.to_str()?, size);
    let (program, args) = words.split_first()?;
    let done = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let drawn = std::fs::read(&output).ok();
    std::fs::remove_file(&output).missing_ok().log_err();
    drawn.filter(|_| done.is_ok_and(|status| status.success()))
}
