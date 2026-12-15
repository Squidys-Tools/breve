//! The operating system under breve on Linux, behind the same names as `src/win32/` so shared
//! code calls one `os` module. What isn't ported yet answers as a machine without the feature
//! would: no reading, no event, `false`.

pub mod apps;
pub mod battery;
pub mod brightness;
pub mod clipboard;
pub mod clock;
pub mod displays;
mod dragdrop;
pub mod earbuds;
pub mod escape;
pub mod explorer;
pub mod folder;
pub mod grab;
mod hook;
pub mod hotkey;
pub mod http;
pub mod inbox;
pub mod keys;
pub mod location;
pub mod meter;
pub mod mixer;
pub mod notifications;
pub mod paste;
pub mod power;
pub mod process;
pub mod sendto;
pub mod share;
mod shell;
pub mod sound;
pub mod sysinfo;
pub mod thumbnail;
pub mod volume;
mod window;

pub use dragdrop::{DragOutcome, DropEvent, drag_files_out, watch_drop_refusals};
pub use hook::{HookEvent, set_edge, spawn_mouse_hook};
pub use process::window_exe;
pub use shell::{
    MenuEntry, bring_to_front, exe_description, move_new, open_path, pick_files, popup_menu,
    show_in_folder,
};
pub use window::{
    Capsule, Clip, apply_focus_styles, apply_overlay_styles, cursor_monitor, cursor_over,
    foreground_window, fullscreen_over, monitor_at, monitor_top_center, move_window,
    move_window_under, restore_foreground, round_corners, set_acrylic, set_clip, set_visible,
    window_rect,
};

use std::ffi::c_void;

pub use std::io::Result;

/// A window as the OS layer names it: on Linux, GPUI's raw handle (a Wayland surface or an X11
/// window), opaque to everything but this module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(
    clippy::upper_case_acronyms,
    reason = "the name shared code uses on Windows too"
)]
pub struct HWND(pub *mut c_void);

impl Default for HWND {
    fn default() -> Self {
        HWND(std::ptr::null_mut())
    }
}

pub fn hwnd_from_raw(handle: raw_window_handle::RawWindowHandle) -> Option<HWND> {
    match handle {
        raw_window_handle::RawWindowHandle::Wayland(h) => Some(HWND(h.surface.as_ptr())),
        raw_window_handle::RawWindowHandle::Xlib(h) => Some(HWND(h.window as *mut c_void)),
        raw_window_handle::RawWindowHandle::Xcb(h) => {
            Some(HWND(h.window.get() as usize as *mut c_void))
        }
        _ => None,
    }
}

/// No apartments to enter on Linux: `f` runs as it is.
pub fn with_mta<T>(f: impl FnOnce() -> T) -> T {
    f()
}

/// Where an app keeps its data for this user, `$XDG_DATA_HOME` or `~/.local/share`, read
/// through `var`.
pub fn data_home(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    match var("XDG_DATA_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => Some(dir.into()),
        None => var("HOME").map(|home| std::path::PathBuf::from(home).join(".local/share")),
    }
}

/// The panel's theme isn't read yet: the icon for a dark one.
pub fn light_taskbar() -> bool {
    false
}

pub struct HeldKeys {
    pub ctrl: bool,
    pub shift: bool,
}

/// Not read on Linux yet: GPUI's own modifiers are all there is.
pub fn held_keys() -> HeldKeys {
    HeldKeys {
        ctrl: false,
        shift: false,
    }
}
