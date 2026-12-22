//! Where breve was started from, which is not always what `current_exe` says on Linux.

use std::io;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The file that starts this breve, as first asked: on Linux `current_exe` follows the file once an
/// update renames it, and names one that is gone once a package replaces it.
pub(crate) fn path() -> io::Result<PathBuf> {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    match EXE.get() {
        Some(exe) => Ok(exe.clone()),
        None => started().map(|exe| EXE.get_or_init(|| exe).clone()),
    }
}

#[cfg(windows)]
fn started() -> io::Result<PathBuf> {
    std::env::current_exe()
}

/// An AppImage runs from a mount of its own each time; the file to start is the AppImage.
#[cfg(target_os = "linux")]
fn started() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(appimage(&exe).unwrap_or(exe))
}

/// The AppImage `exe` runs from. Its variables reach every program it starts, so they count only
/// for an exe inside its mount.
#[cfg(target_os = "linux")]
pub(crate) fn appimage(exe: &std::path::Path) -> Option<PathBuf> {
    let mount = std::env::var_os("APPDIR").filter(|dir| !dir.is_empty())?;
    let file = std::env::var_os("APPIMAGE").filter(|file| !file.is_empty())?;
    exe.starts_with(mount).then(|| file.into())
}
