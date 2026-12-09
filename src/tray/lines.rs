//! What the tray icon's menu lists, top to bottom, and how tall each line is.

use crate::update;
use model::update::Nightly;

/// The menu's and the submenu's widths, in logical pixels.
pub(super) const WIDTH: f32 = 250.0;
pub(super) const SUB_WIDTH: f32 = 200.0;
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
    Clear,
    Stash,
    /// Show the floating player, or hide it while it is out.
    Player(bool),
    Clipboard,
    Launcher,
    Options,
    Settings,
    Store,
    /// A kit's line, by its place in the menu's kit lines.
    Kit(usize),
    AddHeadset,
    Update(Nightly),
    Quit,
}

impl Item {
    /// The label, with `&` before its access key.
    pub(super) fn label(self) -> &'static str {
        match self {
            Item::Show => "&Show ledge",
            Item::Clear => "&Clear ledge",
            Item::Stash => "Sho&w stash",
            Item::Player(out) => ["Show floating &player", "Hide floating &player"][out as usize],
            Item::Clipboard => "Clipboard &history",
            Item::Launcher => "App &launcher",
            Item::Options => "&Options",
            Item::Settings => "Se&ttings…",
            Item::Store => "&Kit Store…",
            Item::Kit(_) => "",
            Item::AddHeadset => "&Add my headset…",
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

/// Where line `at` starts, from the top of the window.
pub(super) fn top_of(lines: &[Line], at: usize) -> f32 {
    PAD + lines[..at].iter().map(|line| line.height()).sum::<f32>()
}

/// The menu's lines; the floating player's only with Now Playing (`player` is whether it is out),
/// the launcher's while its kit is on, and `kits` lines of the kits' after the clipboard.
pub(super) fn lines(player: Option<bool>, kits: usize, launcher: bool) -> Vec<Line> {
    let mut lines = vec![Line::Header, Line::Gap];
    lines.extend([Item::Show, Item::Clear, Item::Stash].map(Line::Item));
    lines.extend(player.map(|out| Line::Item(Item::Player(out))));
    lines.push(Line::Item(Item::Clipboard));
    if launcher {
        lines.push(Line::Item(Item::Launcher));
    }
    if kits > 0 {
        lines.push(Line::Gap);
        lines.extend((0..kits).map(|at| Line::Item(Item::Kit(at))));
    }
    lines.extend([
        Line::Gap,
        Line::Item(Item::Options),
        Line::Item(Item::Settings),
        Line::Item(Item::Store),
        Line::Item(Item::AddHeadset),
        Line::Gap,
    ]);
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
    fn every_line_of_the_menu_has_its_own_access_key() {
        let fixed = [
            Item::Show,
            Item::Clear,
            Item::Stash,
            Item::Player(false),
            Item::Clipboard,
            Item::Launcher,
            Item::Options,
            Item::Settings,
            Item::Store,
            Item::AddHeadset,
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
