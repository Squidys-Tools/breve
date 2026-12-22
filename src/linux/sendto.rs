//! *Send to Breve* in the file managers' right-click menus, for Explorer's "Send to > Breve". The
//! file manager starts the exe with the selected paths; the running breve takes them
//! (`linux::inbox`). The entries are the setting: it is on while any file manager has one.

use std::io;
use std::path::Path;

use super::file_menus::Entry;

pub fn is_enabled() -> bool {
    Entry::SendTo.is_there()
}

pub fn enable(exe: &Path) -> io::Result<()> {
    Entry::SendTo.add(exe);
    if is_enabled() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no file manager here has a menu breve can add to",
        ))
    }
}

pub fn disable() -> io::Result<()> {
    Entry::SendTo.remove();
    Ok(())
}

pub fn refresh(exe: &Path) {
    if is_enabled() {
        Entry::SendTo.refresh(exe);
    }
}

/// The entries name the icon, and the icon theme has the picture.
pub fn show_icon(_exe: &Path, _icon: u16) {}
