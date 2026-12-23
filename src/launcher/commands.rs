//! Breve's own commands, listed in the launcher as "Command" rows.

use crate::os::HWND;
use gpui::{App, Entity, Global, WeakEntity};

use crate::command::Command;
use crate::icons::Icon;
use crate::{Island, log, os};
use model::launcher::{Entry, Kind};

struct IslandHandle(WeakEntity<Island>);

impl Global for IslandHandle {}

/// Where the launcher's commands find the island. Set once it exists at startup.
pub(crate) fn set_island(cx: &mut App, island: &Entity<Island>) {
    cx.set_global(IslandHandle(island.downgrade()));
}

/// When a command is listed.
#[derive(Clone, Copy)]
enum Shown {
    Always,
    /// While this kit is on.
    Kit(&'static str),
    /// While clipboard history is on.
    Clipboard,
    /// On Windows: pairing a headset reads Windows' Bluetooth.
    Windows,
    /// On Linux, where breve has a lock screen of its own.
    Linux,
}

/// A command the launcher can list.
struct Listed {
    /// Its `--do` words.
    words: &'static str,
    name: &'static str,
    kind: Kind,
    icon: Icon,
    shown: Shown,
}

const fn listed(words: &'static str, name: &'static str, icon: Icon, shown: Shown) -> Listed {
    Listed {
        words,
        name,
        kind: Kind::Command,
        icon,
        shown,
    }
}

/// Every command the launcher can list. Each kit's own command is here beside breve's, so the
/// launcher reaches everything a click in the notch or the tray does.
const COMMANDS: [Listed; 22] = [
    listed("open ledge", "Show Ledge", Icon::Inbox, Shown::Always),
    listed("clear-ledge", "Clear Ledge", Icon::Delete, Shown::Always),
    listed("stash", "Show Stash", Icon::Stash, Shown::Always),
    listed("player", "Floating Player", Icon::Music, Shown::Always),
    listed(
        "open settings",
        "Breve Settings",
        Icon::Settings,
        Shown::Always,
    ),
    listed("store", "Kit Store", Icon::Kits, Shown::Always),
    listed(
        "add-headset",
        "Add My Headset",
        Icon::Headphones,
        Shown::Windows,
    ),
    listed(
        "clipboard",
        "Clipboard History",
        Icon::Copy,
        Shown::Clipboard,
    ),
    Listed {
        kind: Kind::Page,
        ..listed("files", "Search Files", Icon::Folder, Shown::Always)
    },
    Listed {
        kind: Kind::Page,
        ..listed("emoji", "Emojis", Icon::Smile, Shown::Kit("emoji"))
    },
    Listed {
        kind: Kind::Page,
        ..listed(
            "calculator-history",
            "Calculator History",
            Icon::Reset,
            Shown::Always,
        )
    },
    Listed {
        kind: Kind::Page,
        ..listed("snippets", "Search Snippets", Icon::File, Shown::Always)
    },
    Listed {
        kind: Kind::Page,
        ..listed("new-snippet", "Create Snippet", Icon::Add, Shown::Always)
    },
    listed(
        "import-snippets",
        "Import Snippets",
        Icon::Download,
        Shown::Always,
    ),
    listed(
        "export-snippets",
        "Export Snippets",
        Icon::FolderExport,
        Shown::Always,
    ),
    listed(
        "sound",
        "Switch Sound Output",
        Icon::VolumeHigh,
        Shown::Always,
    ),
    listed("magnify", "Magnify", Icon::Search, Shown::Kit("magnify")),
    listed(
        "copy-text",
        "Copy Text from Screen",
        Icon::CopyText,
        Shown::Kit("copytext"),
    ),
    listed(
        "spotless",
        "Spotless",
        Icon::Sparkles,
        Shown::Kit("spotless"),
    ),
    listed("camera", "Camera", Icon::Camera, Shown::Kit("camera")),
    listed("lock", "Lock Screen", Icon::Lock, Shown::Linux),
    listed("quit", "Quit Breve", Icon::Close, Shown::Always),
];

/// The glyph a command's row shows.
pub(crate) fn icon(id: &str) -> Icon {
    COMMANDS
        .iter()
        .find(|command| id.strip_prefix("breve:") == Some(command.words))
        .map_or(Icon::Sparkles, |command| command.icon)
}

/// The commands the launcher lists now, with the ids `breve:<--do words>`.
pub(crate) fn entries(cx: &App) -> Vec<Entry> {
    let island = cx
        .try_global::<IslandHandle>()
        .and_then(|handle| handle.0.upgrade());
    let kit_on = |id: &str| {
        island
            .as_ref()
            .is_some_and(|island| island.read(cx).kits.is_on(id))
    };
    entries_for(|shown| match shown {
        Shown::Always => true,
        Shown::Kit(id) => kit_on(id),
        Shown::Clipboard => crate::clipboard::is_enabled(),
        Shown::Windows => cfg!(windows),
        Shown::Linux => cfg!(target_os = "linux"),
    })
}

fn entries_for(shown: impl Fn(Shown) -> bool) -> Vec<Entry> {
    COMMANDS
        .iter()
        .filter(|command| shown(command.shown))
        .map(|command| Entry {
            id: format!("breve:{}", command.words),
            name: command.name.into(),
            kind: command.kind,
            path: None,
            quick: Vec::new(),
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
        | Command::CalculatorHistory
        | Command::Snippets
        | Command::Files
        | Command::NewSnippet
        | Command::ImportSnippets
        | Command::ExportSnippets
        | Command::Switcher { .. }
        | Command::Magnify
        | Command::Sound
        | Command::CopyText
        | Command::Spotless
        | Command::Camera
        | Command::Cutout
        | Command::QuickConvert(_)
        | Command::LocalSend(_)
        | Command::Blip(_) => {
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
        let entries = entries_for(|_| true);
        assert_eq!(entries.len(), COMMANDS.len());
        for entry in entries {
            let words: Vec<String> = (entry.id.strip_prefix("breve:").unwrap())
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            assert!(Command::parse(&words).is_some(), "{}", entry.id);
        }
    }

    #[test]
    fn a_kits_command_is_listed_only_while_its_kit_is_on() {
        let listed = |kit: &str, id: &str| {
            entries_for(|shown| match shown {
                Shown::Kit(on) => on == kit,
                Shown::Always | Shown::Clipboard | Shown::Windows | Shown::Linux => false,
            })
            .iter()
            .any(|entry| entry.id == id)
        };
        assert!(listed("emoji", super::super::emoji::ID));
        assert!(!listed("magnify", super::super::emoji::ID));
        assert!(listed("magnify", "breve:magnify"));
        assert!(!listed("emoji", "breve:clipboard"));
    }

    #[test]
    fn the_emoji_row_turns_to_a_page() {
        let entries = entries_for(|_| true);
        let emoji = entries
            .iter()
            .find(|entry| entry.id == super::super::emoji::ID);
        assert_eq!(emoji.map(|entry| entry.kind), Some(Kind::Page));
    }
}
