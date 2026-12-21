//! What Cleaner needs of Windows: the folders its places hang from, and the Recycle Bin.

use std::io;
use std::path::{Path, PathBuf};

use windows::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    SHFILEOPSTRUCTW, SHFileOperationW,
};
use windows::core::PCWSTR;

use super::{wide, with_sta};
use model::cleaner::{Roots, System};

pub fn system() -> (System, Roots) {
    let var = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .unwrap_or_default()
    };
    let roots = Roots {
        home: var("USERPROFILE"),
        local: var("LOCALAPPDATA"),
        temp: var("TEMP"),
    };
    (System::Windows, roots)
}

/// Move `path` to the Recycle Bin, so it can be put back. Runs the shell's own operation, which
/// pumps messages: call it from a thread of its own. Without `FOF_WANTNUKEWARNING`,
/// `FOF_NOCONFIRMATION` deletes for good what the bin is too small for; with it the shell asks.
pub fn trash(path: &Path) -> io::Result<()> {
    // The shell wants a list of names, ended by an empty one.
    let mut from = wide(path);
    from.push(0);
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO
            | FOF_NOCONFIRMATION
            | FOF_WANTNUKEWARNING
            | FOF_NOERRORUI
            | FOF_SILENT)
            .0 as u16,
        ..Default::default()
    };
    let code = with_sta(|| unsafe { SHFileOperationW(&mut operation) });
    if code != 0 || operation.fAnyOperationsAborted.as_bool() {
        return Err(io::Error::other(format!(
            "the Recycle Bin refused {} ({code:#x})",
            path.display()
        )));
    }
    Ok(())
}
