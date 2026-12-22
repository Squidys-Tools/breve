//! The window in front, as arranging sees it, and putting it somewhere. A window's own rectangle
//! reaches past what is seen of it (invisible borders to resize it by), so what is read and asked
//! for is the visible frame, and the borders are worked out from the window each time.

use std::path::PathBuf;

use image::RgbaImage;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    MONITOR_DEFAULTTONEAREST, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetForegroundWindow, GetWindowLongPtrW, GetWindowPlacement, IsZoomed,
    SHOW_WINDOW_CMD, SW_MAXIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
    SetWindowPos, ShowWindow, WINDOWPLACEMENT, WS_THICKFRAME,
};

use crate::log::LogErr;
use crate::os::{self, switcher};
use model::arrange::{Placement, Window};
use model::float::Rect;

/// The window to arrange, and the program that made it, for its icon.
pub struct Front {
    pub window: Window,
    pub exe: Option<PathBuf>,
}

/// The window in front, if it can be arranged: one Alt+Tab would offer, and not a fullscreen app's.
pub(super) fn window_in_front() -> Option<HWND> {
    // SAFETY: a plain query.
    let hwnd = unsafe { GetForegroundWindow() };
    (!hwnd.is_invalid() && switcher::offered(hwnd) && !os::fullscreen_over(HWND::default()))
        .then_some(hwnd)
}

pub fn front() -> Option<Front> {
    let hwnd = window_in_front()?;
    let frame = frame(hwnd)?;
    // SAFETY: plain queries on a window handle.
    let (maximized, style) = unsafe {
        (
            IsZoomed(hwnd).as_bool(),
            GetWindowLongPtrW(hwnd, GWL_STYLE) as u32,
        )
    };
    Some(Front {
        window: Window {
            id: hwnd.0 as usize,
            frame,
            restored: if maximized {
                normal(hwnd).unwrap_or(frame)
            } else {
                frame
            },
            maximized,
            resizable: style & WS_THICKFRAME.0 != 0,
        },
        exe: os::window_exe(hwnd),
    })
}

/// `front`'s icon, `size` pixels square.
pub fn icon(front: &Front, size: i32) -> Option<RgbaImage> {
    os::with_mta(|| os::thumbnail::file(front.exe.as_deref()?, size))
}

/// The work area of the display that covers `area`.
pub fn work_area(area: Rect) -> Rect {
    let middle = ((area.left + area.right) / 2, (area.top + area.bottom) / 2);
    os::monitor_at(middle).map_or(area, |(work, _)| work)
}

/// Put window `id` at `to`, on a thread of its own: an app slow to answer holds up whoever moves it.
pub fn place(id: usize, to: Placement) {
    let spawned = std::thread::Builder::new()
        .name("breve-arrange".into())
        .spawn(move || put(HWND(id as *mut _), to));
    spawned.log_err();
}

fn put(hwnd: HWND, to: Placement) {
    // SAFETY: plain queries and window calls on a handle that may have gone, which then fail
    // harmlessly.
    unsafe {
        let zoomed = IsZoomed(hwnd).as_bool();
        match to {
            Placement::Maximized(work) => {
                let middle = POINT {
                    x: (work.left + work.right) / 2,
                    y: (work.top + work.bottom) / 2,
                };
                let there = MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST);
                // A window maximizes on the monitor it is on.
                if MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) != there {
                    if zoomed {
                        show(hwnd, SW_RESTORE);
                    }
                    move_to(hwnd, within(work));
                }
                show(hwnd, SW_MAXIMIZE);
            }
            Placement::Frame(wanted) => {
                if zoomed {
                    show(hwnd, SW_RESTORE);
                }
                move_to(hwnd, wanted);
                // On a monitor of another scale the window's borders changed, and it may have
                // sized itself again as it arrived.
                if frame(hwnd).is_some_and(|now| now != wanted) {
                    move_to(hwnd, wanted);
                }
            }
        }
    }
}

/// The middle half of `work`: where a window restores to after it was maximized on a new monitor.
fn within(work: Rect) -> Rect {
    let (width, height) = (work.right - work.left, work.bottom - work.top);
    Rect {
        left: work.left + width / 4,
        top: work.top + height / 4,
        right: work.right - width / 4,
        bottom: work.bottom - height / 4,
    }
}

unsafe fn show(hwnd: HWND, how: SHOW_WINDOW_CMD) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "returns whether it was visible before, not an error"
    )]
    let _ = unsafe { ShowWindow(hwnd, how) };
}

/// Move the visible frame of `hwnd` to `wanted`.
fn move_to(hwnd: HWND, wanted: Rect) {
    let (Some(outer), Some(seen)) = (os::window_rect(hwnd), frame(hwnd)) else {
        return;
    };
    let (left, top) = (
        wanted.left - (seen.left - outer.left),
        wanted.top - (seen.top - outer.top),
    );
    let (right, bottom) = (
        wanted.right + (outer.right - seen.right),
        wanted.bottom + (outer.bottom - seen.bottom),
    );
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    // SAFETY: a plain window call. Windows refuses it for an elevated app's window.
    unsafe { SetWindowPos(hwnd, None, left, top, right - left, bottom - top, flags) }.log_err();
}

/// What is seen of the window.
fn frame(hwnd: HWND) -> Option<Rect> {
    let mut seen = RECT::default();
    // SAFETY: DWM writes one RECT into `seen`.
    let read = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut seen).cast(),
            size_of::<RECT>() as u32,
        )
    };
    match read {
        Ok(()) => Some(rect(seen)),
        Err(_) => os::window_rect(hwnd),
    }
}

/// Where a maximized window goes when restored. Windows gives it from the corner of the work
/// area, and with the invisible borders on, which are left as they are.
fn normal(hwnd: HWND) -> Option<Rect> {
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: fills in the struct, whose length is set.
    unsafe { GetWindowPlacement(hwnd, &mut placement) }.log_err()?;
    Some(rect(placement.rcNormalPosition))
}

fn rect(from: RECT) -> Rect {
    Rect {
        left: from.left,
        top: from.top,
        right: from.right,
        bottom: from.bottom,
    }
}
