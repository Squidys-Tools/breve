//! Arranging windows on X11: the keys, grabbed while the held one is down ([`keys`]), and the
//! active window, read and moved as a taskbar would ([`place`]). Wayland lets no app do either, so
//! there the kit hears nothing.

mod keys;
mod place;

pub use keys::{heard, listen};
pub use place::{Front, displays, front, icon, place, sees_through, work_area};

/// No desktop is asked for its accent colour yet.
pub fn accent() -> Option<u32> {
    None
}
