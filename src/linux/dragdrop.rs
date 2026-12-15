//! Files dragged out of breve and drags refused over it.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use std::io;
use std::path::PathBuf;

use super::HWND;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragOutcome {
    Dropped,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropEvent {
    Refused,
}

pub fn watch_drop_refusals(_hwnd: HWND, _tx: async_channel::Sender<DropEvent>) {}

pub fn drag_files_out(_hwnd: HWND, _paths: &[PathBuf]) -> io::Result<DragOutcome> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "dragging files out isn't on Linux yet",
    ))
}
