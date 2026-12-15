//! The app launcher: a hotkey (Alt+Space unless changed) drops a search over the Start menu's
//! apps and breve's own commands out of the top edge of the screen the cursor is on, the clipboard
//! palette's sibling. Its emoji page (`emoji`) is the Emoji picker kit's. The rules are in
//! `model::launcher`.

mod actions;
mod cache;
pub(crate) mod commands;
pub(crate) mod emoji;
mod icons;
pub(crate) mod index;
mod keys;
#[cfg(windows)]
mod launch;
#[cfg(target_os = "linux")]
#[path = "../linux/launch.rs"]
mod launch;
pub(crate) mod palette;
mod store;
mod view;

use crate::kit_shortcut::KitShortcut;
use crate::os::hotkey::Slot;
use model::hotkey::LAUNCHER_DEFAULT;

pub(crate) static SHORTCUT: KitShortcut =
    KitShortcut::new(Slot::Launcher, "LauncherShortcut", LAUNCHER_DEFAULT, || {
        SHORTCUT.press()
    });
