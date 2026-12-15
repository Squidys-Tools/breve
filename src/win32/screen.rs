//! Reading the screen, once, for Magnify: GDI's copy of a monitor, which has every window on it.

use std::io;

use crate::backdrop::snapshot;
use model::float::Rect;

/// The pixels of `area` (physical screen pixels), as top-down BGRA rows, and their width and
/// height.
pub fn read(area: Rect) -> io::Result<(u32, u32, Vec<u8>)> {
    let bgra = snapshot(area).map_err(io::Error::other)?;
    let size = |far: i32, near: i32| u32::try_from(far - near).unwrap_or(0);
    Ok((
        size(area.right, area.left),
        size(area.bottom, area.top),
        bgra,
    ))
}
