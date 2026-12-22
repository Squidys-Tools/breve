//! Putting a history entry back on the clipboard and pasting it into the app that was in
//! front, or typing text into it. Each waits on other apps, so call them from a worker thread,
//! never the UI thread.

use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

use super::clipboard::{WINDOW, open};
use super::{foreground_window, insert, restore_foreground};

use crate::log::LogErr;

const CF_DIB: u32 = 8;
pub(super) const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

pub enum Data {
    Text(String),
    Files(Vec<PathBuf>),
    /// `CF_DIB` bytes (see `model::dib::encode`).
    Dib(Vec<u8>),
}

/// Put `data` on the clipboard, in place of what is there.
pub fn put(data: &Data) -> bool {
    put_owned(data, HWND::default())
}

/// As [`put`], with `fallback` owning the clipboard when there is no history window to (history
/// off): the clipboard takes data only from an owner window.
pub fn put_owned(data: &Data, fallback: HWND) -> bool {
    let (format, bytes) = match data {
        Data::Text(text) => (CF_UNICODETEXT, wide_bytes(text.encode_utf16())),
        Data::Files(files) => (CF_HDROP, drop_files(files)),
        Data::Dib(dib) => (CF_DIB, dib.clone()),
    };
    let mut owner = HWND(WINDOW.load(Ordering::Relaxed) as *mut _);
    if owner.0.is_null() {
        owner = fallback;
    }
    if owner.0.is_null() {
        return false;
    }
    unsafe {
        if !open(owner) {
            return false;
        }
        let set = EmptyClipboard().is_ok() && set(format, &bytes);
        CloseClipboard().log_err();
        set
    }
}

/// Hand the global memory to the clipboard, which owns it once this succeeds.
pub(super) unsafe fn set(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else {
            return false;
        };
        let ptr = GlobalLock(global);
        if ptr.is_null() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a freed handle comes back NULL, which reads as failure"
            )]
            let _ = GlobalFree(Some(global));
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
        #[expect(
            clippy::let_underscore_must_use,
            reason = "the last unlock returns FALSE with no error"
        )]
        let _ = GlobalUnlock(global);
        if SetClipboardData(format, Some(HANDLE(global.0))).is_err() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a freed handle comes back NULL, which reads as failure"
            )]
            let _ = GlobalFree(Some(global));
            return false;
        }
        true
    }
}

/// UTF-16 code units, then a terminating zero, as bytes.
pub(super) fn wide_bytes(units: impl Iterator<Item = u16>) -> Vec<u8> {
    units.chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// A `DROPFILES` header (20 bytes: where the list starts, a point, two flags with wide names
/// set) and the paths, each ending in a zero, the list in another.
fn drop_files(files: &[PathBuf]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for v in [20u32, 0, 0, 0, 1] {
        bytes.extend(v.to_le_bytes());
    }
    for file in files {
        bytes.extend(wide_bytes(file.as_os_str().encode_wide()));
    }
    bytes.extend([0, 0]);
    bytes
}

/// How long the app gets to come back to the front before the paste is given up.
const FRONT_TIMEOUT: Duration = Duration::from_millis(500);

/// Whether text can be put into another app here.
pub const TYPES: bool = true;

/// Bring `previous` back to the front and press the keys that paste in it; whether the keys went.
/// If it never comes to the front the keys would land somewhere else, so none are sent; the
/// entry stays on the clipboard.
pub fn paste_into(previous: HWND) -> bool {
    if !bring_back(previous) {
        return false;
    }
    insert::send(&insert::paste(&class_name(previous)))
}

/// Bring `previous` back to the front and type `text` into it as Unicode keystrokes, leaving
/// the clipboard alone; whether the keys went. None go if it never comes to the front.
pub fn type_into(previous: HWND, text: &str) -> bool {
    if !bring_back(previous) {
        return false;
    }
    insert::send(&insert::typed(text))
}

/// Bring `previous` back to the front and put `text` into it as a snippet's (`insert`), stepping
/// the caret back `back` characters; whether it went.
pub fn insert_into(previous: HWND, text: &str, back: usize) -> bool {
    bring_back(previous) && insert::insert(0, text, back)
}

/// Bring `previous` back to the front; whether it got there in time for keys to reach it.
fn bring_back(previous: HWND) -> bool {
    restore_foreground(previous);
    // Windows says nothing to a thread with no window when the foreground changes, so look,
    // briefly, until it has.
    let deadline = Instant::now() + FRONT_TIMEOUT;
    while foreground_window() != previous {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

pub(super) fn class_name(window: HWND) -> String {
    let mut class = [0u16; 256];
    let len = unsafe { GetClassNameW(window, &mut class) } as usize;
    String::from_utf16_lossy(&class[..len.min(class.len())])
}
