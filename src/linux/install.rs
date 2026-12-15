//! Installing breve. A Linux install is a package's job, not breve's: nothing to register.

use std::path::Path;

pub fn register(_exe: &Path) {}

pub fn show_icon(_exe: &Path, _icon: u16) {}

pub fn install_if_asked() -> bool {
    false
}

pub fn uninstall_if_asked() -> bool {
    false
}
