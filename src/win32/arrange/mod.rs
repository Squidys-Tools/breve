//! Arranging windows on Windows: the keys, read on their way to the app in front ([`keys`]), and
//! the window in front, read and moved from outside its app ([`place`]).

mod keys;
mod place;

pub use super::displays::all as displays;
pub(in crate::os) use keys::keeps;
pub use keys::{heard, listen};
pub use place::{Front, front, icon, place, work_area};

/// Whether a see-through window is: DWM always composes.
pub fn sees_through() -> bool {
    true
}

/// The user's accent colour, 0xRRGGBB. Windows saves it as 0xAABBGGRR.
pub fn accent() -> Option<u32> {
    let saved = super::user_dword(r"Software\Microsoft\Windows\DWM", "AccentColor")?;
    let [_, blue, green, red] = saved.to_be_bytes();
    Some(u32::from_be_bytes([0, red, green, blue]))
}
