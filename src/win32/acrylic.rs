//! The system's acrylic blur behind a window, and the corners DWM rounds it by.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::core::{s, w};

use crate::log::LogErr;

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    /// 0xAABBGGRR
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct CompositionAttribData {
    attrib: u32,
    data: *mut c_void,
    size: usize,
}

const WCA_ACCENT_POLICY: u32 = 0x13;
const ACCENT_DISABLED: u32 = 0;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

/// Turn on the system acrylic blur behind the window, tinted with `tint` (0xRRGGBBAA).
///
/// Uses the undocumented `SetWindowCompositionAttribute`, which is how GPUI's own
/// `WindowBackgroundAppearance::Blurred` works on Windows. It is called directly here
/// only to choose the tint, since GPUI's version hardcodes a near-clear one.
///
/// The blur fills the window's whole rectangle and, on current Windows 11, ignores
/// `SetWindowRgn`, so the window has to *be* the shape that should be blurred
/// (see `Island::sync_window`) and DWM rounds its corners ([`round_corners`]).
pub fn set_acrylic(hwnd: HWND, tint: Option<u32>) {
    type SetWindowCompositionAttribute =
        unsafe extern "system" fn(HWND, *mut CompositionAttribData) -> i32;
    unsafe {
        let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else {
            return;
        };
        let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else {
            return;
        };
        let set_attr: SetWindowCompositionAttribute = std::mem::transmute(proc);
        let [r, g, b, a] = tint.unwrap_or(0).to_be_bytes();
        let mut accent = AccentPolicy {
            state: if tint.is_some() {
                ACCENT_ENABLE_ACRYLICBLURBEHIND
            } else {
                ACCENT_DISABLED
            },
            flags: 0,
            gradient_color: u32::from_le_bytes([r, g, b, a]),
            animation_id: 0,
        };
        let mut data = CompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            data: &mut accent as *mut _ as *mut c_void,
            size: std::mem::size_of::<AccentPolicy>(),
        };
        if set_attr(hwnd, &mut data) == 0 {
            eprintln!("breve: SetWindowCompositionAttribute failed; no glass blur");
        }
    }
}

/// Ask DWM to round the window's corners (and so its acrylic backdrop) by the system radius.
pub fn round_corners(hwnd: HWND) {
    let preference = DWMWCP_ROUND;
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const _ as *const c_void,
            std::mem::size_of_val(&preference) as u32,
        )
        .log_err();
    }
}
