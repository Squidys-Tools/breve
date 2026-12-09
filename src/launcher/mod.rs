//! The app launcher: a hotkey (Alt+Space unless changed) drops a search over the Start menu's
//! apps and breve's own commands out of the top edge of the screen the cursor is on, the clipboard
//! palette's sibling. The rules are in `model::launcher`.

mod cache;
pub(crate) mod commands;
#[expect(dead_code, reason = "the launcher's window uses these next")]
mod icons;
pub(crate) mod index;
#[expect(dead_code, reason = "the launcher's window uses these next")]
mod launch;
pub(crate) mod palette;
mod shortcut;

pub(crate) use shortcut::{activate, deactivate, set_shortcut, shortcut, taken};
