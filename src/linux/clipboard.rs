//! The clipboard as the history sees it. Not watched on Linux yet.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use model::clipboard::Content;
use model::dib;

pub struct Copy {
    pub content: Content,
    pub pixels: Option<dib::Rgba>,
    pub app: Option<PathBuf>,
}

pub static WATCHING: AtomicBool = AtomicBool::new(true);

/// Whether this process may keep the history in `dir`; one breve at a time, as on Windows.
pub fn claim(_dir: &Path) -> bool {
    false
}

pub fn spawn(
    _on_copy: impl Fn(Copy) + Send + Sync + 'static,
    _on_hotkey: impl Fn(usize) + Send + Sync + 'static,
) {
}
