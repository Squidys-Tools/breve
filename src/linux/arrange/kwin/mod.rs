//! Arranging on KDE's Wayland, where KWin does what no app may: it runs breve's scripts
//! ([`script`]), which hear the key and move the window. The other keys come to a surface of
//! breve's own ([`keys`]).

mod keys;
mod place;
mod script;

pub(super) use keys::listen;
pub(in crate::os) use keys::{key, lost, modifiers};
pub(super) use place::{displays, front, place, pointer, work_area};
