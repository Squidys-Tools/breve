//! Shell shortcuts (`.lnk`) to the exe, in one of the user's known folders: Send to, Start.

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoTaskMemFree, IPersistFile,
    STGM_READ,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, KF_FLAG_DEFAULT, SHCNE_UPDATEITEM, SHCNF_PATHW, SHChangeNotify,
    SHGetKnownFolderPath, ShellLink,
};
use windows::core::{GUID, HSTRING, Interface, Result};

use crate::win32::with_com;

/// `name` in the known folder `folder`, if the folder can be found.
pub fn in_folder(folder: &GUID, name: &str) -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?;
        let found = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        Some(PathBuf::from(found?).join(name))
    }
}

fn shell_link() -> Result<IShellLinkW> {
    unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
}

/// Write a shortcut at `link` that starts `exe` and shows its icon resource `icon`.
pub fn write(link: &Path, exe: &Path, description: &str, icon: u16) -> Result<()> {
    with_com(COINIT_APARTMENTTHREADED, || unsafe {
        let shortcut = shell_link()?;
        let exe_path = HSTRING::from(exe.as_os_str());
        shortcut.SetPath(&exe_path)?;
        // A negative index names an icon by its resource id rather than its position.
        shortcut.SetIconLocation(&exe_path, -i32::from(icon))?;
        if let Some(dir) = exe.parent() {
            shortcut.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        shortcut.SetDescription(&HSTRING::from(description))?;
        let link_path = HSTRING::from(link.as_os_str());
        shortcut.cast::<IPersistFile>()?.Save(&link_path, true)?;
        // Start and Explorer cache a shortcut's icon until told it changed.
        SHChangeNotify(
            SHCNE_UPDATEITEM,
            SHCNF_PATHW,
            Some(link_path.as_ptr().cast()),
            None,
        );
        Ok(())
    })
}

/// The exe a shortcut starts, if it can be read.
pub fn target(link: &Path) -> Option<PathBuf> {
    with_com(COINIT_APARTMENTTHREADED, || unsafe {
        let shortcut = shell_link().ok()?;
        shortcut
            .cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(link.as_os_str()), STGM_READ)
            .ok()?;
        let mut buf = [0u16; 32768];
        shortcut.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let len = buf.iter().position(|&c| c == 0)?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    })
}

/// The icon resource a shortcut names, if it names one by id (see [`write`]).
pub fn icon(link: &Path) -> Option<u16> {
    with_com(COINIT_APARTMENTTHREADED, || unsafe {
        let shortcut = shell_link().ok()?;
        shortcut
            .cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(link.as_os_str()), STGM_READ)
            .ok()?;
        let mut path = [0u16; 32768];
        let mut index = 0;
        shortcut.GetIconLocation(&mut path, &mut index).ok()?;
        u16::try_from(index.checked_neg()?).ok()
    })
}

/// Move the shortcut at `first` to `link`, unless `link` is already there. True if it moved.
pub fn rename(first: &Path, link: &Path) -> std::io::Result<bool> {
    if link.exists() || !first.exists() {
        return Ok(false);
    }
    std::fs::rename(first, link).map(|()| true)
}

/// Remove the shortcut. Succeeds if it was already gone.
pub fn remove(link: Option<PathBuf>) -> std::io::Result<()> {
    match link.map(std::fs::remove_file) {
        Some(Err(err)) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::{LogErr, MissingOk};

    #[test]
    fn a_shortcut_round_trips_its_target() {
        let dir = std::env::temp_dir().join(format!("breve-test-{}-shortcut", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let link = dir.join("breve.lnk");
        let exe = dir.join("breve.exe");
        write(&link, &exe, "test", 1).unwrap();
        let read = target(&link);
        assert_eq!(icon(&link), Some(1));
        remove(Some(link.clone())).unwrap();
        let gone = !link.exists();
        remove(Some(link)).unwrap();
        std::fs::remove_dir_all(&dir).missing_ok().log_err();
        assert_eq!(read, Some(exe));
        assert!(gone);
    }

    #[test]
    fn a_rename_never_overwrites_a_shortcut() {
        let dir = std::env::temp_dir().join(format!("breve-test-{}-rename", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (first, link) = (dir.join("legacy.lnk"), dir.join("current.lnk"));
        std::fs::write(&first, "first").unwrap();
        let moved = rename(&first, &link).unwrap()
            && !first.exists()
            && std::fs::read_to_string(&link).unwrap() == "first";
        std::fs::write(&first, "second").unwrap();
        let again = rename(&first, &link).unwrap();
        let kept = std::fs::read_to_string(&link).unwrap();
        let none = rename(&dir.join("gone.lnk"), &dir.join("new.lnk")).unwrap();
        std::fs::remove_dir_all(&dir).missing_ok().log_err();
        assert!(moved);
        assert!(!again && !none);
        assert_eq!(kept, "first");
    }
}
