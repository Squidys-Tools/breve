//! The window switcher's Win32 side: the keys it reads on their way to the app in front
//! ([`keys`]), the windows it lists and switches to ([`list`]), and their live thumbnails,
//! which DWM draws into the switcher's own window ([`thumbs`]).

mod keys;
mod list;
mod thumbs;

pub use keys::{closed, heard, listen};
pub use list::{Window, activate, close, windows};
pub use thumbs::Thumbs;
