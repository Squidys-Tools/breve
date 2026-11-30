//! Hearing the displays change (a monitor plugged in or out, a resolution, the primary monitor,
//! the taskbar), and where the notch hangs once they have.
//!
//! GPUI's windows hear the broadcasts but keep them to themselves, and only top-level windows get
//! them, so a hidden top-level window of its own listens on a thread of its own.

use std::sync::OnceLock;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW,
    SPI_SETWORKAREA, TranslateMessage, WM_DISPLAYCHANGE, WM_SETTINGCHANGE, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::w;

use crate::log::LogErr;

static CHANGES: OnceLock<async_channel::Sender<()>> = OnceLock::new();

/// A message each time the displays change. One change brings several broadcasts; while one is
/// waiting to be read the rest are dropped, since the reader looks at the displays afresh.
pub fn changes() -> async_channel::Receiver<()> {
    let (tx, rx) = async_channel::bounded(1);
    if CHANGES.set(tx).is_err() {
        return rx;
    }
    std::thread::Builder::new()
        .name("topsy-displays".into())
        .spawn(|| unsafe { listen() })
        .log_err();
    rx
}

unsafe fn listen() {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: module.into(),
            lpszClassName: w!("topsy-displays"),
            ..Default::default()
        };
        RegisterClassW(&class);
        if CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("topsy-displays"),
            w!("topsy"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        )
        .log_err()
        .is_none()
        {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "says whether a character message was posted, not an error"
            )]
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let work_area = msg == WM_SETTINGCHANGE && wparam.0 == SPI_SETWORKAREA.0 as usize;
    if (msg == WM_DISPLAYCHANGE || work_area)
        && let Some(tx) = CHANGES.get()
    {
        tx.try_send(()).ok();
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Where the notch hangs: the horizontal centre and top edge of the primary monitor, in physical
/// screen pixels, and that monitor's scale factor.
pub fn primary_top_center() -> Option<((i32, i32), f32)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut _dpi_y) = (96u32, 96u32);
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _dpi_y).log_err();
    }
    let r = info.rcMonitor;
    Some((((r.left + r.right) / 2, r.top), dpi as f32 / 96.0))
}
