//! The windows Alt+Tab offers, in the order they sit on screen (front to back, which is the
//! order they were last used in), and switching to or closing one.

use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GA_ROOTOWNER, GWL_EXSTYLE, GetAncestor, GetForegroundWindow,
    GetLastActivePopup, GetLayeredWindowAttributes, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, PostMessageW, SW_RESTORE, SetForegroundWindow,
    ShowWindow, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

use crate::log::LogErr;

/// A window the switcher can offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    /// Its handle, as a number so it can cross threads.
    pub id: usize,
    pub title: String,
    /// The program that made it, for its icon and name.
    pub exe: Option<PathBuf>,
    /// DWM draws it live. It has no picture of a minimized window: its card shows the one kept of
    /// it, or its program's icon.
    pub live: bool,
}

/// The windows Alt+Tab would offer, most recently used first; none of breve's own.
pub fn windows() -> Vec<Window> {
    let mut found: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `found`, which outlives the call.
    unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut Vec<HWND> as isize)) }.log_err();
    found
        .into_iter()
        .filter(|&hwnd| offered(hwnd))
        .map(|hwnd| Window {
            id: hwnd.0 as usize,
            title: title(hwnd),
            exe: crate::os::window_exe(hwnd),
            // SAFETY: a plain query on a window handle.
            live: !unsafe { IsIconic(hwnd) }.as_bool(),
        })
        .collect()
}

unsafe extern "system" fn each(hwnd: HWND, found: LPARAM) -> BOOL {
    // SAFETY: `found` is the vector `windows` passed in.
    let found = unsafe { &mut *(found.0 as *mut Vec<HWND>) };
    found.push(hwnd);
    BOOL(1)
}

fn title(hwnd: HWND) -> String {
    // SAFETY: reads the title into a buffer of its length.
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let got = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..got.max(0) as usize])
    }
}

/// Windows' own test, after Raymond Chen's account of it: a visible, uncloaked window with a
/// title, that its owner chain would activate, and not a tool window unless it asks to be on the
/// taskbar; and one that can really be seen.
pub(in crate::os) fn offered(hwnd: HWND) -> bool {
    // SAFETY: plain queries on a window handle, which may have gone; each then answers no.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let app = ex & WS_EX_APPWINDOW.0 != 0;
        if !app && ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        let read = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        );
        if read.is_ok() && cloaked != 0 {
            return false;
        }
        if !IsIconic(hwnd).as_bool() && !seen(hwnd, ex) {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return false;
        }
        app || last_active(hwnd) == hwnd
    }
}

/// Whether a window that isn't minimized could be seen at all: not wholly transparent, of some
/// size, and on a screen. Apps keep windows "hidden" these ways (a launcher waiting for its
/// shortcut) that Windows still calls visible.
fn seen(hwnd: HWND, ex: u32) -> bool {
    // SAFETY: plain queries on a window handle.
    unsafe {
        if ex & WS_EX_LAYERED.0 != 0 {
            let (mut alpha, mut flags) = (0u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
            let read = GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags));
            if read.is_ok() && flags.contains(LWA_ALPHA) && alpha == 0 {
                return false;
            }
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err()
            || rect.right <= rect.left
            || rect.bottom <= rect.top
        {
            return false;
        }
        !MonitorFromRect(&rect, MONITOR_DEFAULTTONULL).is_invalid()
    }
}

/// The window activating `hwnd`'s root owner would bring up.
fn last_active(hwnd: HWND) -> HWND {
    // SAFETY: plain queries; each step moves to a window that exists or returns the same one.
    unsafe {
        let mut walk = GetAncestor(hwnd, GA_ROOTOWNER);
        loop {
            let next = GetLastActivePopup(walk);
            if next == walk || IsWindowVisible(next).as_bool() {
                return next;
            }
            walk = next;
        }
    }
}

/// Bring window `id` to the front, restored if it was minimized.
pub fn activate(id: usize) {
    let hwnd = HWND(id as *mut _);
    // SAFETY: plain window calls on a handle that may have gone, which then fail harmlessly.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "returns whether it was visible before, not an error"
            )]
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        // Windows lets the process that had the last input event take the foreground: an empty
        // mouse event makes that breve.
        let nudge = INPUT {
            r#type: INPUT_MOUSE,
            ..Default::default()
        };
        SendInput(&[nudge], size_of::<INPUT>() as i32);
        if SetForegroundWindow(hwnd).as_bool() {
            return;
        }
        // Refused: join the front window's input queue for a moment, which lifts the lock.
        let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let ours = GetCurrentThreadId();
        let joined = front != ours && AttachThreadInput(ours, front, true).as_bool();
        BringWindowToTop(hwnd).log_err();
        if !SetForegroundWindow(hwnd).as_bool() {
            eprintln!("breve: Windows would not bring the window to the front");
        }
        if joined {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "detaching a queue we joined; nothing to do if it fails"
            )]
            let _ = AttachThreadInput(ours, front, false);
        }
    }
}

/// Ask window `id` to close, as its close button would.
pub fn close(id: usize) {
    // SAFETY: posting WM_CLOSE to a window that may have gone fails harmlessly.
    unsafe { PostMessageW(Some(HWND(id as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.log_err();
}
