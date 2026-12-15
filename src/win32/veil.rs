//! Windows that cover a whole monitor (Wipedown's, Magnify's).

use windows::Win32::Foundation::HWND;

use super::window::{apply_focus_styles, apply_overlay_styles, move_window};
use model::float::Rect;

/// A window that covers a whole monitor is a popup, placed by [`place_veil`] once it is open.
pub fn veil_kind(_keyboard: bool) -> gpui::WindowKind {
    gpui::WindowKind::PopUp
}

/// Put a veil over `area` (physical pixels): GPUI places a popup by logical pixels, which a
/// monitor of another scale rounds differently, so the exact rectangle is set here. In front of
/// everything; the window Windows activates only if `focus` asks for the keys.
pub fn place_veil(hwnd: HWND, area: Rect, focus: bool) {
    if focus {
        apply_focus_styles(hwnd);
    } else {
        apply_overlay_styles(hwnd);
    }
    move_window(
        hwnd,
        area.left,
        area.top,
        area.right - area.left,
        area.bottom - area.top,
        true,
    );
    if focus {
        super::bring_to_front(hwnd);
    }
}
