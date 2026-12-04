//! What Windows knows of an installed topsy: a shortcut in Start, which Start's search and
//! launchers such as Raycast find, and an entry in Settings' Installed apps, whose Uninstall runs
//! `topsy.exe --uninstall`. Both are the user's own, so no admin rights. Only a nightly registers
//! itself, at every launch, so the entries follow the exe if it moves and a development build
//! never shows up in Start. topsy-setup.exe (`crates/setup`) installs one with `--install`.

use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use model::update::EXE;
use windows::Win32::UI::Shell::FOLDERID_Programs;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::{HSTRING, w};

use crate::autostart::{self, RegString, command_for, exe_in};
use crate::log::LogErr;
use crate::win32::{inbox, same_path, sendto, shortcut};
use crate::{app_icon, update};

const INSTALL: &str = "--install";
const UNINSTALL: &str = "--uninstall";
const ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\topsy";
const DESCRIPTION: &str = "A glass island at the top of the screen";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn start_link() -> Option<PathBuf> {
    shortcut::in_folder(&FOLDERID_Programs, "Breve.lnk")
}

fn starts(link: &Path, exe: &Path) -> bool {
    shortcut::target(link).is_some_and(|target| same_path(&target, exe))
}

/// Put this exe in Start and in Installed apps, if it is a nightly.
pub fn register(exe: &Path) {
    if update::STAMP.is_none() {
        return;
    }
    // Start's shortcut from before the app was Breve.
    if let Some(first) = shortcut::in_folder(&FOLDERID_Programs, "topsy.lnk")
        && let Some(link) = start_link()
    {
        shortcut::rename(&first, &link).log_err();
    }
    if let Some(link) = start_link()
        && !starts(&link, exe)
    {
        shortcut::write(&link, exe, DESCRIPTION, app_icon::resource()).log_err();
    }
    let dir = exe.parent().unwrap_or(exe).display().to_string();
    let values = [
        ("DisplayName", "Breve".to_string()),
        ("DisplayVersion", update::VERSION.to_string()),
        ("DisplayIcon", display_icon(exe, app_icon::resource())),
        ("Publisher", "Squidys-Tools".to_string()),
        (
            "URLInfoAbout",
            "https://github.com/Squidys-Tools/topsy".to_string(),
        ),
        ("InstallLocation", dir),
        (
            "UninstallString",
            format!("{} {UNINSTALL}", command_for(exe)),
        ),
    ];
    for (name, data) in values {
        if RegString::new(ENTRY, name).set(&data).log_err().is_none() {
            return;
        }
    }
}

/// Installed apps shows the icon by its resource id, as the Start shortcut does.
fn display_icon(exe: &Path, icon: u16) -> String {
    format!("{},-{icon}", exe.display())
}

/// Show the icon resource `icon` in Start and Installed apps, where they start `exe`.
pub fn show_icon(exe: &Path, icon: u16) {
    if let Some(link) = start_link()
        && starts(&link, exe)
        && shortcut::icon(&link) != Some(icon)
    {
        shortcut::write(&link, exe, DESCRIPTION, icon).log_err();
    }
    let registered = RegString::new(ENTRY, "UninstallString").value();
    if registered.is_some_and(|command| same_path(&exe_in(&command), exe)) {
        let shown = RegString::new(ENTRY, "DisplayIcon");
        shown.set(&display_icon(exe, icon)).log_err();
    }
}

fn asked(flag: &str) -> bool {
    std::env::args_os().nth(1).is_some_and(|arg| arg == flag)
}

/// `topsy.exe --install`, which topsy-setup.exe runs on the exe it unpacked: copy this exe to
/// `%LOCALAPPDATA%\Programs\topsy`, over the topsy there (asked to quit first), and start it
/// there, where it registers itself. A failure is shown here: the setup only waits for this to
/// end. True if this launch asked for it.
pub fn install_if_asked() -> bool {
    if !asked(INSTALL) {
        return false;
    }
    if let Err(err) = std::env::current_exe().and_then(|exe| install(&exe)) {
        let text = HSTRING::from(format!("Breve couldn't be installed.\n\n{err}"));
        unsafe { MessageBoxW(None, &text, w!("Breve setup"), MB_OK | MB_ICONERROR) };
    }
    true
}

fn install(from: &Path) -> io::Result<()> {
    let base = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::other("There's no local app data folder."))?;
    let dir = PathBuf::from(base).join("Programs").join("topsy");
    fs::create_dir_all(&dir)?;
    let exe = dir.join(EXE);
    inbox::quit(&exe);
    fs::copy(from, &exe)?;
    Command::new(&exe).current_dir(&dir).spawn().map(drop)
}

/// `topsy.exe --uninstall`: quit the topsy running this exe, take away each entry that starts
/// this exe, and delete it once this process has gone. The ledge, the clipboard history and the
/// settings stay, as most uninstallers leave a user's data. True if this launch asked for it.
pub fn uninstall_if_asked() -> bool {
    if !asked(UNINSTALL) {
        return false;
    }
    if let Ok(exe) = std::env::current_exe() {
        uninstall(&exe);
    }
    true
}

fn uninstall(exe: &Path) {
    inbox::quit(exe);
    if let Some(link) = start_link()
        && starts(&link, exe)
    {
        shortcut::remove(Some(link)).log_err();
    }
    let registered = RegString::new(ENTRY, "UninstallString").value();
    if registered.is_some_and(|command| same_path(&exe_in(&command), exe)) {
        autostart::remove_key(ENTRY).log_err();
    }
    autostart::forget(exe).log_err();
    sendto::forget(exe).log_err();
    // A running exe can't delete itself; cmd waits a moment for this one to exit.
    Command::new("cmd")
        .raw_arg(format!(
            "/d /c ping -n 3 127.0.0.1 >nul & del /f /q \"{}\"",
            exe.display()
        ))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .log_err();
}
