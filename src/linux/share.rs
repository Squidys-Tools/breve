//! The share sheet. Linux has none to call: LocalSend stands in for it in the menus.

use std::io;
use std::path::PathBuf;

use super::HWND;

/// Whether there is a share sheet, for the menus.
pub const SHEET: bool = false;

pub fn share(_hwnd: HWND, _title: String, _paths: Vec<PathBuf>) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Linux has no share sheet",
    ))
}
