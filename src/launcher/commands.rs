//! Breve's own commands, listed in the launcher as "Command" rows.

use crate::os::HWND;
use gpui::{App, Entity, Global, WeakEntity};

use crate::command::Command;
use crate::{Island, log, os};
use model::launcher::{Entry, Kind};

struct IslandHandle(WeakEntity<Island>);

impl Global for IslandHandle {}

/// Where the launcher's commands find the island. Set once it exists at startup.
pub(crate) fn set_island(cx: &mut App, island: &Entity<Island>) {
    cx.set_global(IslandHandle(island.downgrade()));
}

/// The commands the launcher lists, each `Kind::Command` with the id `breve:<--do words>`.
pub(crate) fn entries() -> Vec<Entry> {
    entries_for(crate::clipboard::is_enabled(), super::emoji::enabled())
}

fn entries_for(clipboard: bool, emoji: bool) -> Vec<Entry> {
    [
        ("open ledge", "Show Ledge"),
        ("clear-ledge", "Clear Ledge"),
        ("stash", "Show Stash"),
        ("player", "Floating Player"),
        ("open settings", "Breve Settings"),
        ("store", "Kit Store"),
        ("add-headset", "Add My Headset"),
        ("clipboard", "Clipboard History"),
        // The launcher turns to its emoji page rather than running this.
        ("emoji", "Emojis"),
        ("quit", "Quit Breve"),
    ]
    .into_iter()
    .filter(|(words, _)| clipboard || *words != "clipboard")
    .filter(|(words, _)| emoji || *words != "emoji")
    // Pairing a headset reads Windows' Bluetooth.
    .filter(|(words, _)| cfg!(windows) || *words != "add-headset")
    .map(|(words, name)| Entry {
        id: format!("breve:{words}"),
        name: name.into(),
        kind: Kind::Command,
        path: None,
    })
    .collect()
}

/// Run the command with this id, as its `--do` does, for the window the launcher came from.
/// Call after the launcher has closed, from a deferred or spawned task, never from inside the
/// launcher window's own update.
pub(crate) fn run(id: &str, previous: usize, cx: &mut App) {
    let Some(words) = id.strip_prefix("breve:") else {
        return;
    };
    let words: Vec<String> = words.split_whitespace().map(str::to_owned).collect();
    let Some(command) = Command::parse(&words) else {
        eprintln!("breve: the launcher lists no such command: {id}");
        return;
    };
    match command {
        Command::Clipboard => {
            if crate::clipboard::is_enabled() {
                crate::clipboard::palette::show(cx, previous);
            } else {
                log("clipboard command ignored: clipboard history is off");
            }
        }
        Command::Open(_)
        | Command::Fold
        | Command::Set(_, _)
        | Command::Tray(_)
        | Command::Launcher
        | Command::Emoji
        | Command::Magnify
        | Command::Spotless
        | Command::Camera
        | Command::Cutout => {
            let Some(island) = cx
                .try_global::<IslandHandle>()
                .and_then(|handle| handle.0.upgrade())
            else {
                return;
            };
            if !command.opens_focused_window() {
                os::restore_foreground(HWND(previous as *mut _));
            }
            island.update(cx, |island, cx| command.apply(island, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_is_a_real_command() {
        let entries = entries_for(true, true);
        assert_eq!(entries.len(), if cfg!(windows) { 10 } else { 9 });
        for entry in entries {
            assert_eq!(entry.kind, Kind::Command);
            let words: Vec<String> = (entry.id.strip_prefix("breve:").unwrap())
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            assert!(Command::parse(&words).is_some(), "{}", entry.id);
        }
    }

    #[test]
    fn clipboard_history_and_emojis_are_listed_only_while_they_are_on() {
        let listed = |clipboard, emoji, id: &str| {
            entries_for(clipboard, emoji)
                .iter()
                .any(|entry| entry.id == id)
        };
        assert!(!listed(false, true, "breve:clipboard"));
        assert!(listed(true, false, "breve:clipboard"));
        assert!(!listed(true, false, super::super::emoji::ID));
        assert!(listed(false, true, super::super::emoji::ID));
    }
}
