//! Explorer's Send to menu has no counterpart on Linux: always off.

use std::io;
use std::path::Path;

pub fn is_enabled() -> bool {
    false
}

pub fn enable(_exe: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Send to is Windows only",
    ))
}

pub fn disable() -> io::Result<()> {
    Ok(())
}

pub fn refresh(_exe: &Path) {}

pub fn show_icon(_exe: &Path, _icon: u16) {}
