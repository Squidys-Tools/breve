//! Reading the screen, once, for Magnify and Copy text: GDI's copy of a monitor, which has every
//! window on it. And hiding the pointer over it.

use std::io;
use std::sync::atomic::{AtomicI32, Ordering};

use windows::Win32::UI::WindowsAndMessaging::ShowCursor;

use crate::glass::desktop;
use gpui_glass::snapshot;
use model::float::Rect;

/// How many times `hide_pointer` counted the pointer down, to count it back up as many.
static HIDDEN_BY: AtomicI32 = AtomicI32::new(0);

/// The pixels of `area` (physical screen pixels), as top-down BGRA rows, and their width and
/// height.
pub fn read(area: Rect) -> io::Result<(u32, u32, Vec<u8>)> {
    let mut bgra = snapshot(desktop(area)).map_err(io::Error::other)?;
    // GDI promises nothing about alpha, and a picture drawn with 0 there shows what is behind it.
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
    let size = |far: i32, near: i32| u32::try_from(far - near).unwrap_or(0);
    Ok((
        size(area.right, area.left),
        size(area.bottom, area.top),
        bgra,
    ))
}

/// [`read`] for each of `areas`.
pub fn read_all(areas: &[Rect]) -> io::Result<Vec<(u32, u32, Vec<u8>)>> {
    areas.iter().map(|area| read(*area)).collect()
}

/// Hide the pointer over the UI thread's windows, or show it again. Windows keeps a count per
/// thread and shows the pointer while it is 0 or more, whatever cursor `WM_SETCURSOR` sets; a
/// mouse plugged in later can have raised it above 0, so it is counted down until it hides.
pub fn hide_pointer(hidden: bool) {
    if hidden {
        let mut times = 0;
        // SAFETY: ShowCursor only moves the calling thread's display count.
        while unsafe { ShowCursor(false) } >= 0 && times < 16 {
            times += 1;
        }
        HIDDEN_BY.store(times + 1, Ordering::Relaxed);
    } else {
        for _ in 0..HIDDEN_BY.swap(0, Ordering::Relaxed) {
            // SAFETY: as above.
            unsafe { ShowCursor(true) };
        }
    }
}
