//! Opening files, the file manager and the few dialogs breve asks for.

use std::ffi::{CString, OsString};
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::HWND;
use crate::log::LogErr;

/// Open a file or folder with its default handler, as a double-click would. Blocks until the
/// handler has started: call it from a thread of its own.
pub fn open_path(path: &Path) -> bool {
    xdg_open(path)
}

/// Open the folder holding `path` with `path` selected, as the file manager's D-Bus interface
/// does; without one, just the folder.
pub fn show_in_folder(path: &Path) -> bool {
    show_items(path).log_err().is_some() || path.parent().is_some_and(xdg_open)
}

fn show_items(path: &Path) -> zbus::Result<()> {
    let connection = zbus::blocking::Connection::session()?;
    connection.call_method(
        Some("org.freedesktop.FileManager1"),
        "/org/freedesktop/FileManager1",
        Some("org.freedesktop.FileManager1"),
        "ShowItems",
        &(vec![file_uri(path)], ""),
    )?;
    Ok(())
}

/// `path` as a `file://` URI, every byte but the unreserved ones and `/` escaped.
pub(super) fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

/// The local file a `file://` URI names; `None` for any other address.
pub(crate) fn file_path(url: &str) -> Option<PathBuf> {
    let encoded = url.strip_prefix("file://")?;
    let bytes = encoded.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                at += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    Some(PathBuf::from(OsString::from_vec(decoded)))
}

fn xdg_open(path: &Path) -> bool {
    Command::new("xdg-open")
        .arg(path)
        .status()
        .is_ok_and(|status| status.success())
}

/// Move a file to a name that must still be free: unlike `fs::rename`, never replaces a file
/// that appeared there since the check.
pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    let c = |path: &Path| {
        CString::new(path.as_os_str().as_bytes()).map_err(|_| io::ErrorKind::InvalidInput)
    };
    let (from, to) = (c(from)?, c(to)?);
    // SAFETY: both are NUL-terminated paths that outlive the call.
    let moved = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if moved == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn exe_description(_exe: &Path) -> Option<String> {
    None
}

/// Give a window the keyboard.
pub fn bring_to_front(hwnd: HWND) {
    if super::x11::on() {
        super::window::apply_focus_styles(hwnd);
    } else {
        super::window::take_keyboard(hwnd);
    }
}

/// Raise a window that may stay open beside the others. On Wayland it is on top already, and takes
/// the keyboard as it appears or, on Sway, at the first click: [`bring_to_front`] would keep the
/// keys from every other window there.
pub fn raise(hwnd: HWND) {
    if super::x11::on() {
        super::window::apply_focus_styles(hwnd);
    }
}

/// No file dialog on Linux yet: nothing is picked.
pub fn pick_files() -> Vec<PathBuf> {
    Vec::new()
}

#[derive(Clone, Copy)]
#[expect(dead_code, reason = "no native menu reads them on Linux yet")]
pub enum MenuEntry {
    Item(usize, &'static str),
    Choice {
        id: usize,
        label: &'static str,
        checked: bool,
        enabled: bool,
    },
    Separator,
}

/// No native popup menu on Linux yet: nothing is chosen.
pub fn popup_menu(_entries: &[MenuEntry]) -> Option<usize> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_uri_escapes_spaces_and_non_ascii_and_reads_back() {
        let path = Path::new("/home/me/My Files/naïve#1.txt");
        assert_eq!(
            file_uri(path),
            "file:///home/me/My%20Files/na%C3%AFve%231.txt"
        );
        assert_eq!(file_path(&file_uri(path)), Some(path.to_path_buf()));
        assert_eq!(file_path("https://i.scdn.co/image/ab67"), None);
    }
}
