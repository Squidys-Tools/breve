//! Windows that cover a whole monitor (Spotless's, Magnify's), or sit in its middle.

use windows::Win32::Foundation::HWND;

use super::window::{apply_focus_styles, apply_overlay_styles, move_window};
use model::float::Rect;

/// A window that covers a whole monitor is a popup, placed by [`place_veil`] once it is open.
pub fn veil_kind(_keyboard: bool) -> gpui::WindowKind {
    gpui::WindowKind::PopUp
}

/// A window that takes the keyboard (Quick convert's menu, the Transform panel) is a popup.
pub fn free_kind(_at: gpui::Point<gpui::Pixels>) -> gpui::WindowKind {
    gpui::WindowKind::PopUp
}

/// A panel in the middle of the screen (the window switcher) is a popup, placed where it opens.
pub fn panel_kind(_at: gpui::Point<gpui::Pixels>) -> gpui::WindowKind {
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
