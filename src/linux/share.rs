//! The share sheet. Linux has none to call yet.

use std::io;
use std::path::PathBuf;

use super::HWND;

pub fn share(_hwnd: HWND, _title: String, _paths: Vec<PathBuf>) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "sharing isn't on Linux yet",
    ))
}
