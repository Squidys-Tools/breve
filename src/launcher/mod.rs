//! The app launcher: a hotkey (Alt+Space unless changed) drops a search over the Start menu's
//! apps and breve's own commands out of the top edge of the screen the cursor is on, the clipboard
//! palette's sibling. The rules are in `model::launcher`.

mod cache;
#[expect(dead_code, reason = "the launcher's window uses these next")]
mod commands;
#[expect(dead_code, reason = "the launcher's window uses these next")]
mod icons;
#[expect(dead_code, reason = "the launcher's window uses these next")]
mod index;
#[expect(dead_code, reason = "the launcher's window uses these next")]
mod launch;
#[expect(dead_code, reason = "the launcher's window uses these next")]
pub(crate) mod palette;
