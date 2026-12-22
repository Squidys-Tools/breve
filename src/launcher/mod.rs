//! The app launcher: a hotkey (Alt+Space unless changed) drops a search over the installed apps
//! and breve's own commands out of the top edge of the screen the cursor is on, the clipboard
//! palette's sibling. It is part of breve, not a kit: it starts with the island. Its emoji page
//! (`emoji`) is the Emoji picker kit's. Any entry can be given an alias and a global shortcut of
//! its own (`assign`, `shortcuts`). The rules are in `model::launcher`; opening an app is
//! `os::launch`. Its snippet pages (`snippets`) are `crate::snippets`' library, and the files it
//! finds (`files`) are `crate::file_search`'s.

mod actions;
mod assign;
mod cache;
mod calc;
pub(crate) mod commands;
pub(crate) mod emoji;
mod files;
pub(crate) mod history;
mod icons;
pub(crate) mod index;
mod keys;
mod list;
pub(crate) mod palette;
pub(crate) mod shortcuts;
pub(crate) mod snippets;
pub(crate) mod store;
mod view;

pub(crate) use assign::heard;
pub(crate) use cache::folder;
use gpui::App;

use crate::file_search::{self, Pace};
use crate::kit_shortcut::KitShortcut;
use crate::os::hotkey::Slot;
use model::hotkey::LAUNCHER_DEFAULT;

pub(crate) static SHORTCUT: KitShortcut =
    KitShortcut::new(Slot::Launcher, "LauncherShortcut", LAUNCHER_DEFAULT, || {
        SHORTCUT.press()
    });

/// Whether the user's clock reads 17:00 rather than 5 PM.
pub(crate) fn hour_24() -> bool {
    calc::hour_24()
}

/// Start the launcher with the island: read its index so the first press isn't the one that
/// waits for the system's app list, refresh it once, and answer the shortcut.
pub(crate) fn start(cx: &mut App) {
    crate::snippets::start(cx);
    index::load();
    file_search::refresh(Pace::Background);
    let refreshed = index::refresh();
    shortcuts::start(cx);
    cx.spawn(async move |cx| {
        while refreshed.recv().await.is_ok() {
            cx.update(|cx| shortcuts::arm(cx));
        }
    })
    .detach();
    let presses = SHORTCUT.activate();
    cx.spawn(async move |cx| {
        while let Ok(previous) = presses.recv().await {
            cx.update(|cx| palette::toggle(cx, previous));
        }
    })
    .detach();
}
