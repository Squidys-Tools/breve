//! Reading the screen, once, for Magnify, and hiding the pointer over it. The screen is read the
//! way the lens does (`glass::capture`), which an X server and the wlroots-style compositors
//! allow. GNOME's and KDE's offer a client nothing without a portal prompt, so there it answers
//! that the screen can't be read.

use std::io;

use glass::capture;
use model::float::Rect;

/// The pixels of `area` (physical screen pixels), as top-down BGRA rows, and their width and
/// height.
pub fn read(area: Rect) -> io::Result<(u32, u32, Vec<u8>)> {
    let backend = capture::detect().map_err(io::Error::other)?;
    let image = capture::read(backend, area).map_err(io::Error::other)?;
    Ok((image.width, image.height, image.bgra))
}

/// Hide the pointer over breve's windows, or show it again: GPUI's platform, patched, does it
/// from the next time the pointer enters one of them.
pub fn hide_pointer(hidden: bool) {
    gpui_platform_linux::hide_pointer(hidden);
}
