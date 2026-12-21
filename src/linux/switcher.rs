//! The window switcher's twin. Wayland lets an app neither list other apps' windows nor read
//! Alt+Tab; that comes with a compositor's toplevel protocol. Until then there are no windows to
//! offer and no keys to hear.

use std::path::PathBuf;

use crate::os::HWND;
use model::float::Rect;
use model::switcher::Heard;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: usize,
    pub title: String,
    pub exe: Option<PathBuf>,
    pub minimized: bool,
}

pub fn heard() -> async_channel::Receiver<Heard> {
    async_channel::bounded(1).1
}

pub fn listen(_on: bool) {}

pub fn closed() {}

pub fn windows() -> Vec<Window> {
    Vec::new()
}

pub fn activate(_id: usize) {}

pub struct Snap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub fn snap(_id: usize) -> Option<std::sync::Arc<Snap>> {
    None
}

pub fn refresh(_ids: Vec<usize>) {}

pub fn close(_id: usize) {}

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
