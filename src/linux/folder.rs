//! The downloads folder and its changes, for the downloads glance.

use std::path::PathBuf;

use model::browser_download::Change;

/// `$XDG_DOWNLOAD_DIR` isn't parsed yet: `~/Downloads`, if it is there.
pub fn downloads() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Downloads")).filter(|dir| dir.is_dir())
}

/// Not watched on Linux yet.
pub fn watch(_dir: PathBuf, _report: impl FnMut(Change) + Send + 'static) {}
