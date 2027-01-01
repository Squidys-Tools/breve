//! How big the notch is for what it shows, in logical pixels.

use model::pager::Page;

use crate::kits::Kits;

/// The notch with one line in it, and its least width open.
pub const LINE: f32 = 32.0;
pub const DROP: (f32, f32) = (200.0, LINE);
pub const OPEN: (f32, f32) = (400.0, 142.0);
/// Four files, and the room around them.
pub const LEDGE: (f32, f32) = (460.0, 152.0);
pub const SETTINGS: (f32, f32) = (560.0, 320.0);
/// The page switch under the open notch, and the gap above it.
pub const SWITCH: (f32, f32) = (176.0, 32.0);
pub const STRIP: f32 = 8.0 + SWITCH.1;
/// The stage the notch moves on: the largest it gets, its ears, its bounce and the switch.
pub const STAGE: (f32, f32) = (760.0, 420.0);

pub fn page(page: Page, kits: &Kits, _files: usize) -> (f32, f32) {
    let (w, h) = match page {
        Page::Home => OPEN,
        Page::Ledge => LEDGE,
        Page::Kits => kits.size(),
        Page::Settings => SETTINGS,
    };
    (w.max(OPEN.0), h)
}
