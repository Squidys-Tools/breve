//! The window switcher's Win32 side: the keys it reads on their way to the app in front
//! ([`keys`]), the windows it lists and switches to ([`list`]), and their live thumbnails,
//! which DWM draws into the switcher's own window ([`thumbs`]), with pictures kept for the
//! minimized ones ([`snaps`]).

mod keys;
mod list;
mod snaps;
mod thumbs;

pub use keys::{asked, closed, heard, listen};
pub(super) use list::offered;
pub use list::{Window, activate, close, windows};
pub use snaps::{Snap, follow, snap};
pub use thumbs::Thumbs;
