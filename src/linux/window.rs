//! Placing and shaping breve's windows. GPUI places them on Linux; what Win32 does by hand here
//! is done there, or not yet at all.

use model::float::Rect;

use super::HWND;

/// What part of a window takes drawing and clicks.
#[expect(dead_code, reason = "windows aren't clipped on Linux yet")]
pub enum Clip {
    Nothing,
    Everything,
    Rounded {
        width: i32,
        height: i32,
        radius: i32,
    },
    Column {
        width: i32,
        height: i32,
        tops: Vec<i32>,
        radius: i32,
    },
    Notch {
        width: i32,
        height: i32,
        ear_slot: i32,
        ear: i32,
        radius: i32,
        capsule: Option<Capsule>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capsule {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// The pointer, the work area of its monitor and that monitor's scale. Wayland doesn't tell an
/// app where the pointer is outside its own windows.
pub fn cursor_monitor() -> Option<((i32, i32), Rect, f32)> {
    None
}

pub fn monitor_at(_at: (i32, i32)) -> Option<(Rect, f32)> {
    None
}

pub fn fullscreen_over(_island: HWND) -> bool {
    false
}

pub fn apply_overlay_styles(_hwnd: HWND) {}

pub fn apply_focus_styles(_hwnd: HWND) {}

pub fn set_acrylic(_hwnd: HWND, _tint: Option<u32>) {}

pub fn round_corners(_hwnd: HWND) {}

pub fn monitor_top_center(_hwnd: HWND) -> Option<(i32, i32)> {
    None
}

pub fn move_window(_hwnd: HWND, _x: i32, _y: i32, _w: i32, _h: i32, _raise: bool) {}

pub fn move_window_under(_hwnd: HWND, _x: i32, _y: i32, _w: i32, _h: i32, _above: HWND) {}

pub fn set_clip(_hwnd: HWND, _clip: Clip) {}

pub fn cursor_over(_hwnd: HWND) -> bool {
    false
}

pub fn window_rect(_hwnd: HWND) -> Option<Rect> {
    None
}

pub fn set_visible(_hwnd: HWND, _visible: bool) {}

/// Wayland keeps which window is in front to itself.
pub fn foreground_window() -> HWND {
    HWND::default()
}

pub fn restore_foreground(_previous: HWND) {}
