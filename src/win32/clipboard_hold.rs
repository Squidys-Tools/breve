//! Borrowing the clipboard to paste a snippet: what is on it is copied aside, format by format,
//! and put back after. Both times it is marked so that no clipboard history keeps it.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, IsClipboardFormatAvailable,
    RegisterClipboardFormatW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{PCWSTR, w};

use super::clipboard::{open, with_bytes};
use super::paste::{CF_UNICODETEXT, set, wide_bytes};
use crate::log::{LogErr, log};

/// What was on the clipboard, by format.
pub(super) struct Held(Vec<(u32, Vec<u8>)>);

/// Clipboard managers leave alone what has these, and Windows' own history and sync what says 0
/// in the last two.
const PRIVATE: [PCWSTR; 3] = [
    w!("ExcludeClipboardContentFromMonitorProcessing"),
    w!("CanIncludeInClipboardHistory"),
    w!("CanUploadToCloudClipboard"),
];
/// On the clipboard for as long as a snippet is.
const OURS: PCWSTR = w!("breve.snippet");

fn format(name: PCWSTR) -> u32 {
    // SAFETY: `name` is a NUL-terminated literal.
    unsafe { RegisterClipboardFormatW(name) }
}

/// Whether a format's data is plain bytes in global memory: not a GDI handle, a window's own
/// drawing, or OLE's private ones, which mean something only to the app that copied.
fn is_bytes(kind: u32) -> bool {
    const HANDLES: [u32; 4] = [2, 3, 9, 14];
    let ole = [w!("DataObject"), w!("Ole Private Data")];
    !HANDLES.contains(&kind)
        && !(0x80..=0x8e).contains(&kind)
        && !(0x200..=0x3ff).contains(&kind)
        && !ole.iter().any(|name| format(*name) == kind)
}

/// Run `f` with the clipboard open for a window of this thread's: it takes data only from one.
/// The window is gone after, so an app that copies next never waits on it.
pub(super) unsafe fn with_clipboard<T>(f: impl FnOnce() -> T) -> Option<T> {
    unsafe {
        let window: HWND = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
        .log_err()?;
        let done = open(window).then(|| {
            let done = f();
            CloseClipboard().log_err();
            done
        });
        DestroyWindow(window).log_err();
        done
    }
}

pub(super) unsafe fn mark_private() {
    for name in PRIVATE {
        if !unsafe { set(format(name), &[0; 4]) } {
            log("clipboard: a copy could not be marked private");
        }
    }
}

/// Put `text` on the clipboard and keep what was there; None if another app has it.
pub(super) fn hold(text: &str) -> Option<Held> {
    // Windows' own text boxes break a line only at both.
    let text = text.replace('\n', "\r\n");
    // SAFETY: the clipboard is this thread's from open to close; each format is read as bytes
    // only when it is some.
    unsafe {
        with_clipboard(|| {
            let mut formats = Vec::new();
            let mut kind = EnumClipboardFormats(0);
            while kind != 0 {
                if is_bytes(kind)
                    && let Some(bytes) = with_bytes(kind, |bytes| Some(bytes.to_vec()))
                {
                    formats.push((kind, bytes));
                }
                kind = EnumClipboardFormats(kind);
            }
            EmptyClipboard().log_err()?;
            let held = Held(formats);
            let put =
                set(CF_UNICODETEXT, &wide_bytes(text.encode_utf16())) && set(format(OURS), &[0; 4]);
            if !put {
                held.restore();
                return None;
            }
            mark_private();
            Some(held)
        })?
    }
}

impl Held {
    /// Put it back, unless something else was copied meanwhile.
    pub(super) fn give_back(self) {
        // SAFETY: as in `hold`.
        let given = unsafe {
            with_clipboard(|| {
                if IsClipboardFormatAvailable(format(OURS)).is_ok()
                    && EmptyClipboard().log_err().is_some()
                {
                    self.restore();
                }
            })
        };
        if given.is_none() {
            log("clipboard: another app holds it, so the snippet stays there");
        }
    }

    /// With the clipboard open and empty.
    unsafe fn restore(&self) {
        for (kind, bytes) in &self.0 {
            if !unsafe { set(*kind, bytes) } {
                log(&format!("clipboard: format {kind} was not put back"));
            }
        }
        if !self.0.is_empty() {
            unsafe { mark_private() };
        }
    }
}
