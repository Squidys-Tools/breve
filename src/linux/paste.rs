//! Putting things on the clipboard and pasting them. GPUI writes text; the rest isn't here yet.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use std::path::PathBuf;

use super::HWND;

pub enum Data {
    Text(String),
    Files(Vec<PathBuf>),
    Dib(Vec<u8>),
}

pub fn put(_data: &Data) -> bool {
    false
}

pub fn put_owned(_data: &Data, _fallback: HWND) -> bool {
    false
}

pub fn paste_into(_previous: HWND) -> bool {
    false
}
