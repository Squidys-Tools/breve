//! The Win32 glue GPUI doesn't expose: the overlay window, the focusable windows, drag and drop,
//! the shell, and the global mouse hook, plus the small helpers they share.

mod acrylic;
pub mod adverts;
pub mod apps;
pub mod arrange;
pub mod battery;
pub mod blip;
pub mod bluetooth;
pub mod brightness;
pub mod camera;
pub mod cleaner;
pub mod clipboard;
mod clipboard_hold;
pub mod clock;
mod dialog;
pub mod displays;
mod dragdrop;
pub mod earbuds;
pub mod emoji;
pub mod escape;
pub mod explorer;
pub mod folder;
pub mod grab;
mod hook;
pub mod hotkey;
pub mod http;
pub mod inbox;
pub mod inputlock;
mod insert;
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
mod picker;
pub mod power;
pub mod process;
pub mod registry;
pub mod running;
pub mod screen;
pub mod sendto;
pub mod share;
mod shell;
pub mod shortcut;
pub mod sound;
pub mod switcher;
pub mod sysinfo;
pub mod thumbnail;
pub mod typing;
pub mod update;
mod veil;
pub mod volume;
mod window;

pub use acrylic::{round_corners, set_acrylic};
pub use dialog::{bring_to_front, raise};
pub use dragdrop::{DragOutcome, DropEvent, drag_files_out, draggable, watch_drop_refusals};
pub use hook::{HookEvent, pause_gestures, press, set_edge, spawn_mouse_hook};
pub use menu::{Entry as MenuEntry, popup as popup_menu};
pub use picker::pick_files;
pub use process::window_exe;
pub use shell::{app_name, exe_description, move_new, open_path, show_in_folder};
pub use veil::{free_kind, panel_kind, place_veil, veil_kind};
pub use window::{
    Capsule, Clip, SHOWS_ONCE_PLACED, apply_focus_styles, apply_overlay_styles, attach,
    cursor_monitor, cursor_over, foreground_window, fullscreen_over, monitor_at,
    monitor_top_center, move_window, move_window_under, note_edge, note_hover, restore_foreground,
    set_clip, set_visible, window_kind, window_rect,
};

use std::ffi::c_void;
use std::os::windows::fs::MetadataExt;

use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
};
use windows::Win32::System::Com::{
    COINIT, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED, CoInitializeEx,
    CoUninitialize,
};

pub use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_SHIFT,
};
use windows::core::HSTRING;
pub use windows::core::Result;

pub fn hwnd_of(window: &gpui::Window) -> Option<HWND> {
    let handle = raw_window_handle::HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        raw_window_handle::RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut c_void)),
        _ => None,
    }
}

/// Whether two paths name the same file, as Windows compares them: without regard to case.
pub fn same_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

/// Whether two paths lead to the same file, through any links: Scoop starts an app through a link to
/// its version's folder, and Windows names a running exe by the folder itself.
pub fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    same_path(a, b)
        || a.canonicalize()
            .is_ok_and(|a| b.canonicalize().is_ok_and(|b| same_path(&a, &b)))
}

/// `s` as the NUL-terminated UTF-16 the Windows APIs take.
pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// `f` on a thread in COM's multithreaded apartment.
pub fn with_mta<T>(f: impl FnOnce() -> T) -> T {
    with_com(COINIT_MULTITHREADED, f)
}

/// `f` on a thread in a single-threaded apartment, as the shell's verbs want.
pub fn with_sta<T>(f: impl FnOnce() -> T) -> T {
    with_com(COINIT_APARTMENTTHREADED, f)
}

/// Run `f` with COM set up on this thread, which a fresh thread doesn't have and the shell's
/// APIs need. A single-threaded apartment only answers calls from other apartments while it
/// pumps messages, so a thread that doesn't pump and calls out-of-process handlers (thumbnails)
/// wants `COINIT_MULTITHREADED`.
pub fn with_com<T>(apartment: COINIT, f: impl FnOnce() -> T) -> T {
    let com = unsafe { CoInitializeEx(None, apartment | COINIT_DISABLE_OLE1DDE) };
    let result = f();
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    result
}

/// Whether reading the file reads a disk of this machine: one only in OneDrive's cloud, or
/// another's, is downloaded whole by the first byte read.
pub fn is_here(facts: &std::fs::Metadata) -> bool {
    let away = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    facts.file_attributes() & away.0 == 0
}

/// Where an app keeps its data for this user, `%LOCALAPPDATA%`, read through `var`.
pub fn data_home(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    var("LOCALAPPDATA").map(std::path::PathBuf::from)
}

/// Whether the taskbar is light: it follows the system theme, not the apps' one.
pub fn light_taskbar() -> bool {
    const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    user_dword(PERSONALIZE, "SystemUsesLightTheme") == Some(1)
}

/// A DWORD value under `HKEY_CURRENT_USER`, if it is there.
pub fn user_dword(key: &str, name: &str) -> Option<u32> {
    let mut value = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    Some(value)
}

/// The modifier keys down right now.
pub struct HeldKeys {
    pub ctrl: bool,
    pub shift: bool,
}

/// Which modifiers are down, read from the keyboard itself: the island never has the keyboard,
/// so its thread's key state (what GPUI's event modifiers come from) can be stale.
pub fn held_keys() -> HeldKeys {
    let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 };
    HeldKeys {
        ctrl: down(VK_CONTROL),
        shift: down(VK_SHIFT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;

    #[test]
    fn a_file_is_the_same_through_a_link_to_its_folder() {
        let root = std::env::temp_dir().join(format!("breve-test-{}-link", std::process::id()));
        let (version, current) = (root.join("0.1.1"), root.join("current"));
        fs::create_dir_all(&version).unwrap();
        fs::write(version.join("breve.exe"), "").unwrap();
        fs::write(version.join("other.exe"), "").unwrap();
        // A junction, as Scoop makes: unlike a symbolic link it takes no admin rights.
        let made = Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .args([&current, &version])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let (real, linked) = (version.join("breve.exe"), current.join("breve.exe"));
        assert!(!same_path(&real, &linked));
        assert!(same_file(&real, &linked));
        assert!(!same_file(&version.join("other.exe"), &linked));
        fs::remove_dir(&current).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }
}
