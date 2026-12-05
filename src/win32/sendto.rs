//! "Send to > Breve" in Explorer's right-click menu: a shortcut to the exe in the user's SendTo
//! folder, which needs no admin rights. Explorer starts the exe with the selected paths; the
//! running breve takes them (`win32::inbox`). Off until switched on, like start-with-Windows.

use std::path::{Path, PathBuf};

use windows::Win32::UI::Shell::FOLDERID_SendTo;
use windows::core::Result;

use crate::app_icon;
use crate::log::LogErr;
use crate::win32::{same_path, shortcut};

/// The shortcut's file name, which is what the Send to menu shows.
const NAME: &str = "Breve.lnk";
/// Its name from before the app was Breve.
const FIRST_NAME: &str = "topsy.lnk";
const DESCRIPTION: &str = "Park on Breve's ledge";

fn system() -> Option<PathBuf> {
    shortcut::in_folder(&FOLDERID_SendTo, NAME)
}

pub fn is_enabled() -> bool {
    system().is_some_and(|link| link.exists())
}

pub fn enable(exe: &Path) -> Result<()> {
    let link = system().ok_or_else(windows::core::Error::empty)?;
    shortcut::write(&link, exe, DESCRIPTION, app_icon::resource())
}

/// Remove the shortcut. Succeeds if it was already gone.
pub fn disable() -> Result<()> {
    Ok(shortcut::remove(system())?)
}

/// Remove the shortcut if it starts `exe`, and leave another exe's alone.
pub fn forget(exe: &Path) -> std::io::Result<()> {
    match system() {
        Some(link) if shortcut::target(&link).is_some_and(|target| same_path(&target, exe)) => {
            shortcut::remove(Some(link))
        }
        Some(_) | None => Ok(()),
    }
}

/// If the shortcut is there but points at an exe that no longer exists (the app was moved or
/// reinstalled), point it at this one. A different exe that still exists is left alone. Called
/// only from a nightly, so a development build never takes it over.
pub fn refresh(exe: &Path) {
    let renamed = shortcut::in_folder(&FOLDERID_SendTo, FIRST_NAME)
        .zip(system())
        .and_then(|(first, link)| shortcut::rename(&first, &link).log_err())
        .unwrap_or(false);
    // A renamed shortcut still carries its first description.
    if let Some(link) = system()
        && let Some(target) = shortcut::target(&link)
        && (!target.exists() || renamed && same_path(&target, exe))
        && let Err(err) = shortcut::write(&link, exe, DESCRIPTION, app_icon::resource())
    {
        eprintln!("breve: could not update the Send to entry: {err}");
    }
}

/// Show the icon resource `icon` on the shortcut, if it starts `exe`.
pub fn show_icon(exe: &Path, icon: u16) {
    if let Some(link) = system()
        && shortcut::target(&link).is_some_and(|target| same_path(&target, exe))
        && shortcut::icon(&link) != Some(icon)
        && let Err(err) = shortcut::write(&link, exe, DESCRIPTION, icon)
    {
        eprintln!("breve: could not update the Send to entry's icon: {err}");
    }
}
