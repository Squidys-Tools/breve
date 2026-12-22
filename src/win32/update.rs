//! How breve updates itself on Windows: always by swapping its own exe, in a folder of the user's.

use std::io;
use std::path::Path;

use model::update::{Installed, PORTABLE, Package, Way};

pub fn way() -> Way {
    Way::Swap(PORTABLE)
}

pub fn make_runnable(_exe: &Path) -> io::Result<()> {
    Ok(())
}

pub fn install_package(_package: Package, _file: &Path) -> io::Result<Installed> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn swap_as_admin(_new: &Path, _exe: &Path) -> io::Result<Installed> {
    Err(io::ErrorKind::PermissionDenied.into())
}
