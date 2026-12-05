//! What a topsy install kept, moved to Breve at the first launch of one: the settings under
//! `HKCU\Software\topsy`, the state in `%LOCALAPPDATA%\topsy`, the start-with-Windows entry and
//! the install itself in `%LOCALAPPDATA%\Programs\topsy`. Only a nightly migrates, and never a
//! scripted run: a development build leaves the install it didn't come from alone. What can't
//! move this launch moves at the next, so nothing here is fatal.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    KEY_READ, KEY_SET_VALUE, REG_VALUE_TYPE, RegEnumKeyExW, RegEnumValueW, RegSetValueExW,
};
use windows::core::{PCWSTR, PWSTR, Result};

use model::clipboard::{Content, Entry};

use crate::autostart::{self, RUN_KEY, RegString};
use crate::log::{LogErr, MissingOk};
use crate::win32::registry::{Key, check};
use crate::win32::{inbox, same_path};
use crate::{config, update};
use model::update::EXE;

const SETTINGS: &str = r"Software\breve";
const LEGACY_SETTINGS: &str = r"Software\topsy";
const LEGACY_UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\topsy";
const LEGACY_VALUE: &str = "topsy";
const LEGACY_EXE: &str = "topsy.exe";

/// Migrate, then say whether the launch goes on. The one time it doesn't: this exe is the
/// legacy install, a copy of it now waits in Breve's place to take over once this one exits.
pub fn run() -> bool {
    if update::STAMP.is_none() || config::get().state.is_some() {
        return true;
    }
    copy_settings();
    move_start_with_windows();
    let Ok(exe) = std::env::current_exe() else {
        return true;
    };
    if legacy_install_dir().is_some_and(|dir| exe.parent().is_some_and(|at| same_path(at, &dir))) {
        // A failure leaves the launch alone in the legacy place; the move retried next launch.
        return !move_install(&exe).log_err().unwrap_or(false);
    }
    remove_legacy_install();
    move_state();
    true
}

fn legacy_install_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Programs").join("topsy"))
}

fn install_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Programs").join("breve"))
}

/// Copy this exe into Breve's install and start it there as an update's restart: it takes over
/// once this one exits, and clears the legacy install then.
fn move_install(exe: &Path) -> Result<bool> {
    let Some(dir) = install_dir() else {
        return Ok(false);
    };
    let target = dir.join(EXE);
    fs::create_dir_all(&dir)?;
    inbox::quit(&target);
    fs::copy(exe, &target)?;
    crate::log(&format!(
        "migrate: moving the install to {}, restarting into it",
        target.display()
    ));
    Command::new(&target)
        .args(std::env::args_os().skip(1))
        .env(config::REPLACES, std::process::id().to_string())
        .current_dir(&dir)
        .spawn()?;
    Ok(true)
}

/// The legacy install, once nothing runs it any more: the exe a legacy inbox answers for, the
/// exe an update stepped aside, the folder if that leaves it empty and its Installed apps entry.
fn remove_legacy_install() {
    let Some(dir) = legacy_install_dir() else {
        return;
    };
    let legacy = dir.join(LEGACY_EXE);
    if !legacy.exists() {
        return;
    }
    // The legacy exe answers to its own class; one already updated into a Breve to ours.
    inbox::quit_legacy(&legacy);
    inbox::quit(&legacy);
    fs::remove_file(&legacy).log_err();
    fs::remove_file(legacy.with_extension("exe.old"))
        .missing_ok()
        .log_err();
    fs::remove_dir(&dir).log_err();
    autostart::remove_key(LEGACY_UNINSTALL).log_err();
}

/// `%LOCALAPPDATA%\topsy` becomes `%LOCALAPPDATA%\breve`, a rename away on the same volume. An
/// existing one wins: what is already Breve's is never overwritten.
fn move_state() {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let base = PathBuf::from(base);
    let (legacy, state) = (base.join("topsy"), base.join("breve"));
    if state.exists() || !legacy.exists() {
        return;
    }
    if fs::rename(&legacy, &state).log_err().is_some() {
        rebase_state_paths(&legacy, &state);
    }
}

/// The persisted state holds absolute paths (a parked screenshot is the common one), which the
/// rename just moved. Rewrite them, or restoration prunes them as missing and the screenshot
/// sweep deletes the captures they meant.
fn rebase_state_paths(legacy: &Path, state: &Path) {
    for file in ["shelf.txt", "basket.txt"] {
        rebase_lines(&state.join(file), legacy, state).log_err();
    }
    let clipboard = state.join("clipboard");
    if let Ok(files) = fs::read_dir(clipboard) {
        for file in files.filter_map(std::result::Result::ok) {
            rebase_entry(&file.path(), legacy, state).log_err();
        }
    }
}

/// The paths in `file`, one per line as the ledge and the stash keep them, rebased from
/// `legacy` to `state`. The full absolute start of the legacy dir can't appear inside another
/// path, so matching it with its separator after it never touches a sibling (`topsy-backup`).
fn rebase_lines(file: &Path, legacy: &Path, state: &Path) -> std::io::Result<()> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    let (from, to) = (
        format!("{}\\", legacy.display()),
        format!("{}\\", state.display()),
    );
    if !text.contains(&from) {
        return Ok(());
    }
    fs::write(file, text.replace(&from, &to))
}

/// A clipboard entry's files rebased the same way, in place, if it keeps any.
fn rebase_entry(file: &Path, legacy: &Path, state: &Path) -> std::io::Result<()> {
    if file.extension().is_none_or(|ext| ext != "json") {
        return Ok(());
    }
    let Ok(mut entry) = serde_json::from_slice::<Entry>(&fs::read(file)?) else {
        return Ok(());
    };
    let Content::Files(paths) = &mut entry.content else {
        return Ok(());
    };
    let mut moved = false;
    for path in paths.iter_mut() {
        if let Ok(rest) = path.strip_prefix(legacy) {
            *path = state.join(rest);
            moved = true;
        }
    }
    if !moved {
        return Ok(());
    }
    let json = serde_json::to_vec(&entry).map_err(std::io::Error::other)?;
    fs::write(file, json)
}

fn move_start_with_windows() {
    move_value(&RegString::new(RUN_KEY, LEGACY_VALUE), &autostart::SYSTEM);
}

/// The start-with-Windows entry moves with the app, command line untouched: the legacy path in
/// it either still exists (the install hasn't moved yet) or a nightly's `refresh` heals it at
/// this very launch.
fn move_value(legacy: &RegString, current: &RegString) {
    let Some(command) = legacy.value() else {
        return;
    };
    if current.value().is_none() {
        current.set(&command).log_err();
    }
    legacy.remove().log_err();
}

/// The settings tree, copied unless Breve already has one; the legacy key stays, for a build
/// rolled back to.
fn copy_settings() {
    if Key::open(SETTINGS, KEY_READ).is_ok() {
        return;
    }
    if copy_tree(LEGACY_SETTINGS, SETTINGS).log_err().is_some() {
        crate::log("migrate: the settings moved to Breve's key");
    }
}

fn copy_tree(src: &str, dst: &str) -> Result<()> {
    let src_key = Key::open(src, KEY_READ)?;
    let dst_key = Key::create(dst, KEY_SET_VALUE)?;
    copy_values(&src_key, &dst_key)?;
    let mut index = 0;
    loop {
        // A key's name is 255 wide chars at most.
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                src_key.0,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        match status {
            ERROR_NO_MORE_ITEMS => return Ok(()),
            ERROR_SUCCESS => {}
            err => return check(err),
        }
        let name = String::from_utf16_lossy(&name[..len as usize]);
        copy_tree(&format!("{src}\\{name}"), &format!("{dst}\\{name}"))?;
        index += 1;
    }
}

fn copy_values(src: &Key, dst: &Key) -> Result<()> {
    // A value's name is 16383 wide chars at most.
    let mut name = vec![0u16; 16384];
    let mut index = 0;
    loop {
        // With no data buffer this pass only sizes the data; the second reads it.
        let mut name_len = name.len() as u32;
        let mut kind = 0u32;
        let mut data_len = 0u32;
        let status = unsafe {
            RegEnumValueW(
                src.0,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut kind),
                None,
                Some(&mut data_len),
            )
        };
        match status {
            ERROR_NO_MORE_ITEMS => return Ok(()),
            ERROR_SUCCESS => {}
            err => return check(err),
        }
        let mut data = vec![0u8; data_len as usize];
        name_len = name.len() as u32;
        check(unsafe {
            RegEnumValueW(
                src.0,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr()),
                Some(&mut data_len),
            )
        })?;
        unsafe {
            check(RegSetValueExW(
                dst.0,
                PCWSTR(name.as_ptr()),
                None,
                REG_VALUE_TYPE(kind),
                Some(&data[..data_len as usize]),
            ))?;
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::wide;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, RegDeleteTreeW};

    struct Scratch(String);

    impl Scratch {
        fn new(tag: &str) -> Self {
            Self(format!("Software\\breve-test-{}-{tag}", std::process::id()))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let path = wide(&self.0);
            unsafe {
                RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()))
                    .ok()
                    .log_err();
            }
        }
    }

    fn write_dword(key: &str, name: &str, value: u32) {
        let key = Key::create(key, KEY_SET_VALUE).unwrap();
        let name = wide(name);
        unsafe {
            RegSetValueExW(
                key.0,
                PCWSTR(name.as_ptr()),
                None,
                REG_DWORD,
                Some(&value.to_le_bytes()),
            )
        }
        .ok()
        .unwrap();
    }

    #[test]
    fn a_tree_copies_its_values_and_subkeys() {
        let src = Scratch::new("copy-src");
        let dst = Scratch::new("copy-dst");
        RegString::new(&src.0, "Text").set("hello").unwrap();
        write_dword(&src.0, "Count", 42);
        RegString::new(&format!("{}\\Droplets", src.0), "weather")
            .set("on")
            .unwrap();

        copy_tree(&src.0, &dst.0).unwrap();

        assert_eq!(
            RegString::new(&dst.0, "Text").value().as_deref(),
            Some("hello")
        );
        assert_eq!(crate::win32::user_dword(&dst.0, "Count"), Some(42));
        assert_eq!(
            RegString::new(&format!("{}\\Droplets", dst.0), "weather")
                .value()
                .as_deref(),
            Some("on")
        );
    }

    #[test]
    fn copying_a_missing_tree_is_an_error_the_caller_ignores() {
        let src = Scratch::new("copy-gone-src");
        let dst = Scratch::new("copy-gone-dst");
        assert!(copy_tree(&src.0, &dst.0).is_err());
    }

    #[test]
    fn the_start_with_windows_value_moves_and_the_legacy_one_goes() {
        let scratch = Scratch::new("run-move");
        let legacy = RegString::new(&scratch.0, LEGACY_VALUE);
        let current = RegString::new(&scratch.0, "breve");
        legacy.set(r#""C:\legacy\topsy.exe""#).unwrap();
        move_value(&legacy, &current);
        assert_eq!(current.value().as_deref(), Some(r#""C:\legacy\topsy.exe""#));
        assert_eq!(legacy.value(), None);
        // A value already there wins over the legacy one, which still goes.
        legacy.set(r#""C:\legacy\topsy.exe""#).unwrap();
        current.set(r#""C:\new\breve.exe""#).unwrap();
        move_value(&legacy, &current);
        assert_eq!(current.value().as_deref(), Some(r#""C:\new\breve.exe""#));
        assert_eq!(legacy.value(), None);
    }
    #[test]
    fn persisted_paths_rebase_to_the_new_state_dir() {
        let dir = std::env::temp_dir().join(format!("breve-test-{}-rebase", std::process::id()));
        let legacy = dir.join("topsy");
        let state = dir.join("breve");
        fs::create_dir_all(&state).unwrap();
        let shelf = state.join("shelf.txt");
        let shot = legacy.join("screenshots").join("shot.png");
        let outside = Path::new(r"D:\elsewhere\file.txt");
        let sibling = legacy.parent().unwrap().join("topsy-backup").join("x.txt");
        let text = format!(
            "{}\n{}\n{}\n",
            shot.display(),
            outside.display(),
            sibling.display()
        );
        fs::write(&shelf, &text).unwrap();

        rebase_lines(&shelf, &legacy, &state).unwrap();

        let back = fs::read_to_string(&shelf).unwrap();
        let mut lines = back.lines();
        let rebased = state.join("screenshots").join("shot.png");
        assert_eq!(lines.next(), Some(rebased.to_str().unwrap()));
        assert_eq!(lines.next(), Some(outside.to_str().unwrap()));
        assert_eq!(lines.next(), Some(sibling.to_str().unwrap()));
        fs::remove_dir_all(&dir).missing_ok().log_err();
    }

    #[test]
    fn a_clipboard_entrys_files_rebase_too() {
        let dir = std::env::temp_dir().join(format!("breve-test-{}-entry", std::process::id()));
        let legacy = dir.join("topsy");
        let state = dir.join("breve");
        fs::create_dir_all(&state).unwrap();
        let file = state.join("1.json");
        let entry = Entry {
            id: 1,
            content: Content::Files(vec![
                legacy.join("screenshots").join("shot.png"),
                PathBuf::from(r"D:\elsewhere\file.txt"),
            ]),
            app: None,
            copied: 1,
            pinned: false,
        };
        fs::write(&file, serde_json::to_vec(&entry).unwrap()).unwrap();

        rebase_entry(&file, &legacy, &state).unwrap();

        let back: Entry = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        let Content::Files(paths) = &back.content else {
            panic!("files stayed files");
        };
        assert_eq!(paths[0], state.join("screenshots").join("shot.png"));
        assert_eq!(paths[1], PathBuf::from(r"D:\elsewhere\file.txt"));
        fs::remove_dir_all(&dir).missing_ok().log_err();
    }
}
