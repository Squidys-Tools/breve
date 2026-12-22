//! The window switcher's Linux side: the windows are the compositor's list (`toplevels`), and its
//! keys come from a surface of breve's own that holds the keyboard while it is up ([`keys`]). The
//! compositor's own key binding opens it, by running `breve --do switcher`. No window has a live
//! picture, so each card shows its app's icon.

mod keys;

use std::path::PathBuf;
use std::sync::Arc;

use super::toplevels;
use crate::os::HWND;
use model::float::Rect;

pub use keys::{asked, closed, heard, listen};
pub(super) use keys::{key, lost, modifiers};
pub use toplevels::close;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: usize,
    pub title: String,
    /// Its app's icon file: Wayland doesn't say which program a window is.
    pub exe: Option<PathBuf>,
    pub live: bool,
}

/// The compositor's windows, most recently used first. Breve's own are layer surfaces, which it
/// doesn't list.
pub fn windows() -> Vec<Window> {
    toplevels::list(|window| Window {
        id: window.id,
        title: window.title().to_owned(),
        exe: window.icon.clone(),
        live: false,
    })
}

/// Switch to a window. The keyboard is let go first: a compositor gives it to no window while a
/// surface holds it.
pub fn activate(id: usize) {
    keys::closed();
    toplevels::activate(id);
}

pub struct Snap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub fn snap(_id: usize) -> Option<Arc<Snap>> {
    None
}

pub fn refresh(_ids: Vec<usize>) {}

pub struct Thumbs;

impl Thumbs {
    pub fn new(_into: HWND) -> Self {
        Thumbs
    }

    pub fn source_size(&mut self, _id: usize) -> Option<(i32, i32)> {
        None
    }

    pub fn show(&mut self, _id: usize, _at: Rect, _opacity: u8) {}

    pub fn hide(&mut self, _id: usize) {}

    pub fn forget(&mut self, _id: usize) {}
}
