//! Breve's own commands, listed in the launcher as "Command" rows. (Stub: the wiring worker
//! fills this in.)

use gpui::App;

use model::launcher::Entry;

/// The commands the launcher lists, each `Kind::Command` with the id `breve:<--do words>`.
pub(crate) fn entries() -> Vec<Entry> {
    Vec::new()
}

/// Run the command with this id, as its `--do` does. Call after the launcher has closed, from a
/// deferred or spawned task, never from inside the launcher window's own update.
pub(crate) fn run(_id: &str, _cx: &mut App) {}
