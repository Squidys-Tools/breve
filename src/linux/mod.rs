//! The operating system under breve on Linux, behind the same names as `src/win32/` so shared
//! code calls one `os` module. What isn't ported yet answers as a machine without the feature
//! would: no reading, no event, `false`.

pub mod apps;
pub mod arrange;
pub mod battery;
pub mod blip;
pub mod brightness;
pub mod camera;
pub mod cleaner;
mod clip;
pub mod clipboard;
pub mod clock;
pub mod displays;
mod dragdrop;
pub mod earbuds;
pub mod emoji;
pub mod escape;
pub mod explorer;
pub mod file_menus;
mod filetype;
pub mod folder;
pub mod grab;
mod hold;
mod hook;
pub mod hotkey;
pub mod http;
pub mod inbox;
pub mod inputlock;
pub mod keys;
pub mod launch;
pub mod location;
mod menu;
pub mod meter;
pub mod mixer;
pub mod network;
pub mod notifications;
pub mod ocr;
pub mod outputs;
pub mod paste;
pub mod pointer;
pub mod power;
pub mod process;
pub mod running;
pub mod screen;
pub mod sendto;
pub mod share;
mod shell;
mod shortcuts;
pub mod sound;
pub mod switcher;
pub mod sysinfo;
pub mod thumbnail;
mod toplevels;
pub mod typing;
pub mod update;
mod veil;
pub mod volume;
mod window;
pub mod x11;

pub use clip::{Capsule, Clip, set_clip};
pub use dragdrop::{DragOutcome, DropEvent, drag_files_out, draggable, watch_drop_refusals};
pub use hook::{HookEvent, pause_gestures, press, set_edge, spawn_mouse_hook};
pub use menu::{Entry as MenuEntry, popup as popup_menu};
pub use process::window_exe;
pub(crate) use shell::file_path;
pub use shell::{
    bring_to_front, exe_description, move_new, open_path, pick_files, raise, show_in_folder,
};
pub use veil::{free_kind, panel_kind, place_veil, veil_kind};
pub use window::{
    apply_focus_styles, apply_overlay_styles, attach, cursor_monitor, cursor_over,
    foreground_window, fullscreen_over, hwnd_of, monitor_at, monitor_top_center, monitor_under,
    move_window, move_window_under, note_edge, note_hover, restore_foreground, round_corners,
    set_acrylic, set_visible, window_kind, window_rect,
};
pub(crate) use window::{later, primary_monitor, wayland_display};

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

/// No apartments to enter on Linux: `f` runs as it is.
pub fn with_mta<T>(f: impl FnOnce() -> T) -> T {
    f()
}

/// Whether reading the file reads a disk of this machine, rather than fetching it from a cloud.
pub fn is_here(_facts: &std::fs::Metadata) -> bool {
    true
}

/// Where an app keeps its data for this user, `$XDG_DATA_HOME` or `~/.local/share`, read
/// through `var`.
pub fn data_home(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    match var("XDG_DATA_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => Some(dir.into()),
        None => var("HOME").map(|home| std::path::PathBuf::from(home).join(".local/share")),
    }
}

/// Make `folder`, or an older breve's, one that only this user can look into: a home folder is open
/// to the machine's other users on some systems.
pub fn keep_private(folder: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    if std::fs::metadata(folder)?.permissions().mode() & 0o077 != 0 {
        std::fs::set_permissions(folder, PermissionsExt::from_mode(0o700))?;
    }
    Ok(())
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
