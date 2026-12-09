//! Breve's own commands, listed in the launcher as "Command" rows.

use gpui::{App, Entity, Global, WeakEntity};

use crate::Island;
use crate::command::Command;
use model::launcher::{Entry, Kind};

struct IslandHandle(
    #[expect(dead_code, reason = "the launcher's window runs these next")] WeakEntity<Island>,
);

impl Global for IslandHandle {}

/// Where the launcher's commands find the island. Set once it exists at startup.
pub(crate) fn set_island(cx: &mut App, island: &Entity<Island>) {
    cx.set_global(IslandHandle(island.downgrade()));
}

/// The commands the launcher lists, each `Kind::Command` with the id `breve:<--do words>`.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the launcher's window uses these next")
)]
pub(crate) fn entries() -> Vec<Entry> {
    [
        ("open ledge", "Show Ledge"),
        ("clear-ledge", "Clear Ledge"),
        ("stash", "Show Stash"),
        ("player", "Floating Player"),
        ("open settings", "Breve Settings"),
        ("store", "Kit Store"),
        ("clipboard", "Clipboard History"),
        ("quit", "Quit Breve"),
    ]
    .into_iter()
    .map(|(words, name)| Entry {
        id: format!("breve:{words}"),
        name: name.into(),
        kind: Kind::Command,
        path: None,
    })
    .collect()
}

/// Run the command with this id, as its `--do` does. Call after the launcher has closed, from a
/// deferred or spawned task, never from inside the launcher window's own update.
#[expect(dead_code, reason = "the launcher's window uses these next")]
pub(crate) fn run(id: &str, cx: &mut App) {
    let Some(words) = id.strip_prefix("breve:") else {
        return;
    };
    let words: Vec<String> = words.split_whitespace().map(str::to_owned).collect();
    let Some(command) = Command::parse(&words) else {
        eprintln!("breve: the launcher lists no such command: {id}");
        return;
    };
    let Some(island) = cx
        .try_global::<IslandHandle>()
        .and_then(|handle| handle.0.upgrade())
    else {
        return;
    };
    island.update(cx, |island, cx| command.apply(island, cx));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_is_a_real_command() {
        let entries = entries();
        assert_eq!(entries.len(), 8);
        for entry in entries {
            assert_eq!(entry.kind, Kind::Command);
            let words: Vec<String> = (entry.id.strip_prefix("breve:").unwrap())
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            assert!(Command::parse(&words).is_some(), "{}", entry.id);
        }
    }
}
