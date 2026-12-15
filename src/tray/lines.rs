//! What the tray icon's menu lists, top to bottom, and how tall each line is.

use crate::settings::Setting;
use crate::update;
use model::update::Nightly;

/// The menu's width, in logical pixels.
pub(super) const WIDTH: f32 = 250.0;
/// Room round the rows, and each kind of line's height.
pub(super) const PAD: f32 = 6.0;
pub(super) const HEADER: f32 = 34.0;
pub(super) const HEADER_ICON: f32 = 24.0;
pub(super) const GAP: f32 = 11.0;
pub(super) const ROW: f32 = 26.0;

/// A command in the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Show,
    Stash,
    /// Show the floating player, or hide it while it is out.
    Player(bool),
    Clipboard,
    Launcher,
    Settings,
    /// A kit's line, by its place in the menu's kit lines.
    Kit(usize),
    Update(Nightly),
    Quit,
}

impl Item {
    /// The label, with `&` before its access key.
    pub(super) fn label(self) -> &'static str {
        match self {
            Item::Show => "&Show ledge",
            Item::Stash => "Sho&w stash",
            Item::Player(out) => ["Show floating &player", "Hide floating &player"][out as usize],
            Item::Clipboard => "Clipboard &history",
            Item::Launcher => "App &launcher",
            Item::Settings => "Se&ttings…",
            Item::Kit(_) => "",
            Item::Update(_) => "&Restart to update",
            Item::Quit => "&Quit Breve",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Header,
    Gap,
    Item(Item),
}

impl Line {
    pub(super) fn height(self) -> f32 {
        match self {
            Line::Header => HEADER,
            Line::Gap => GAP,
            Line::Item(_) => ROW,
        }
    }
}

pub(super) fn height(lines: &[Line]) -> f32 {
    PAD * 2.0 + lines.iter().map(|line| line.height()).sum::<f32>()
}

/// The menu's lines; the ledge's and the stash's only while they hold files, the floating
/// player's only with Now Playing (`player` is whether it is out), the launcher's while its kit
/// is on, and `kits` lines of the kits' after the clipboard.
pub(super) fn lines(
    ledge: bool,
    stash: bool,
    player: Option<bool>,
    kits: usize,
    launcher: bool,
) -> Vec<Line> {
    let mut lines = vec![Line::Header, Line::Gap];
    if ledge {
        lines.push(Line::Item(Item::Show));
    }
    if stash {
        lines.push(Line::Item(Item::Stash));
    }
    lines.extend(player.map(|out| Line::Item(Item::Player(out))));
    if Setting::Clipboard.is_available() {
        lines.push(Line::Item(Item::Clipboard));
    }
    if launcher {
        lines.push(Line::Item(Item::Launcher));
    }
    if kits > 0 {
        lines.push(Line::Gap);
        lines.extend((0..kits).map(|at| Line::Item(Item::Kit(at))));
    }
    lines.extend([Line::Gap, Line::Item(Item::Settings)]);
    if let Some(version) = update::ready() {
        lines.push(Line::Item(Item::Update(version)));
    }
    lines.push(Line::Item(Item::Quit));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kits::STAY_AWAKE_LABELS;
    use model::menu::access_key;

    #[test]
    fn the_ledge_and_the_stash_are_listed_only_while_they_hold_files() {
        let first = |ledge, stash| lines(ledge, stash, None, 0, false)[2..4].to_vec();
        let (show, stash) = (Line::Item(Item::Show), Line::Item(Item::Stash));
        // Clipboard history, where it is ported, else the gap before Settings.
        let next = match Setting::Clipboard.is_available() {
            true => Line::Item(Item::Clipboard),
            false => Line::Gap,
        };
        assert_eq!(first(false, false)[0], next);
        assert_eq!(first(true, false), [show, next]);
        assert_eq!(first(false, true), [stash, next]);
        assert_eq!(first(true, true), [show, stash]);
    }

    #[test]
    fn every_line_of_the_menu_has_its_own_access_key() {
        let fixed = [
            Item::Show,
            Item::Stash,
            Item::Player(false),
            Item::Clipboard,
            Item::Launcher,
            Item::Settings,
            Item::Quit,
        ]
        .map(Item::label);
        for stay in STAY_AWAKE_LABELS {
            let mut keys: Vec<char> = (fixed.iter().copied().chain([stay]))
                .filter_map(access_key)
                .map(|key| key.to_ascii_lowercase())
                .collect();
            let count = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), count, "{stay}: two lines share an access key");
        }
    }
}
