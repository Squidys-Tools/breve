//! The app launcher: a hotkey (Alt+Space unless changed) drops a search over the Start menu's
//! apps and breve's own commands out of the top edge of the screen the cursor is on, the clipboard
//! palette's sibling. The rules are in `model::launcher`.

mod actions;
mod cache;
pub(crate) mod commands;
mod icons;
pub(crate) mod index;
#[cfg(windows)]
mod launch;
#[cfg(target_os = "linux")]
#[path = "../linux/launch.rs"]
mod launch;
pub(crate) mod palette;
mod shortcut;
mod store;
mod view;

pub(crate) use shortcut::{activate, deactivate, set_shortcut, shortcut, taken};
