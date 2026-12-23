//! Arranging on X11: the keys, grabbed while the held one is down ([`keys`]), and the active
//! window, read and moved as a taskbar would ([`place`]).

mod keys;
mod place;

pub(super) use keys::listen;
pub(super) use place::{displays, front, icon, place, sees_through, work_area};
