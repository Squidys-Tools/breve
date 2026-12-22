//! The launcher's actions panel: what can be done with an entry, the keys that do it without
//! the panel, and which actions a search in the panel leaves.

use super::{Entry, Kind};

/// Something to do with a launcher entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    OpenApplication,
    OpenFile,
    /// Turn to the page of files, on this one.
    PreviewFile,
    /// Never read the folder the file is in again.
    LeaveFolderOut,
    CopyFile,
    RunCommand,
    OpenPage,
    /// The app's quick action at this place in its entry's `quick`.
    Quick(usize),
    RunAsAdministrator,
    OpenFileLocation,
    AddFavorite,
    RemoveFavorite,
    MoveUpFavorite,
    MoveDownFavorite,
    SetAlias,
    RemoveAlias,
    SetShortcut,
    RemoveShortcut,
    CopyPath,
    CopyAnswer,
    CopyQuestion,
    /// The answer becomes the search, for another calculation on it.
    PutAnswerInSearch,
    /// A conversion turned around: `10ft in m` to `3.048 m in ft`.
    SwapUnits,
    ShowHistory,
}

impl Action {
    /// What the panel calls it; a quick action is named by the entry's `quick`.
    pub fn label(self, quick: &[String]) -> &str {
        match self {
            Action::Quick(at) => quick.get(at).map_or("", String::as_str),
            Action::OpenApplication => "Open Application",
            Action::OpenFile => "Open",
            Action::PreviewFile => "Preview",
            Action::LeaveFolderOut => "Leave Its Folder out of Search",
            Action::CopyFile => "Copy File",
            Action::RunCommand => "Run Command",
            Action::OpenPage => "Open",
            Action::RunAsAdministrator => "Run as Administrator",
            Action::OpenFileLocation => "Open File Location",
            Action::AddFavorite => "Add to Favorites",
            Action::RemoveFavorite => "Remove from Favorites",
            Action::MoveUpFavorite => "Move Up in Favorites",
            Action::MoveDownFavorite => "Move Down in Favorites",
            Action::SetAlias => "Set Alias\u{2026}",
            Action::RemoveAlias => "Remove Alias",
            Action::SetShortcut => "Set Shortcut\u{2026}",
            Action::RemoveShortcut => "Remove Shortcut",
            Action::CopyPath => "Copy Path",
            Action::CopyAnswer => "Copy Answer",
            Action::CopyQuestion => "Copy Question",
            Action::PutAnswerInSearch => "Put Answer in Search",
            Action::SwapUnits => "Swap Units",
            Action::ShowHistory => "Show History",
        }
    }

    /// The keys that do it from the list, as the panel shows them; empty where it has none.
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Action::OpenApplication | Action::OpenFile | Action::RunCommand | Action::OpenPage => {
                &["\u{21b5}"]
            }
            Action::PreviewFile => &["Tab"],
            Action::LeaveFolderOut => &[],
            Action::CopyFile => &["Ctrl", "C"],
            Action::RunAsAdministrator => &["Ctrl", "\u{21b5}"],
            Action::OpenFileLocation => &["Ctrl", "O"],
            Action::CopyPath => &["Ctrl", "Shift", "C"],
            Action::Quick(_) => &[],
            Action::AddFavorite | Action::RemoveFavorite => &["Ctrl", "Shift", "F"],
            Action::MoveUpFavorite => &["Ctrl", "Shift", "\u{2191}"],
            Action::MoveDownFavorite => &["Ctrl", "Shift", "\u{2193}"],
            Action::SetAlias => &["Ctrl", "Shift", "A"],
            Action::SetShortcut => &["Ctrl", "Shift", "K"],
            Action::RemoveAlias | Action::RemoveShortcut => &[],
            Action::CopyAnswer => &["\u{21b5}"],
            Action::CopyQuestion | Action::ShowHistory => &[],
            Action::PutAnswerInSearch => &["Ctrl", "\u{21b5}"],
            Action::SwapUnits => &["Ctrl", "Shift", "\u{21b5}"],
        }
    }
}

/// What Enter does with an entry of `kind`.
pub fn primary(kind: Kind) -> Action {
    match kind {
        Kind::App => Action::OpenApplication,
        Kind::Command => Action::RunCommand,
        Kind::Page => Action::OpenPage,
        Kind::File => Action::OpenFile,
    }
}

/// What decides an entry's actions beside the entry itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// A file already on the page that shows what is in it.
    pub is_previewed: bool,
    pub favorite: bool,
    /// At either end of the favorites, so it can't move that way.
    pub first_favorite: bool,
    pub last_favorite: bool,
    /// The system can open an app as administrator.
    pub can_elevate: bool,
    pub has_alias: bool,
    pub shortcut: Shortcut,
}

/// What can be done about an entry's shortcut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shortcut {
    /// Nothing: this desktop lets no app have one.
    #[default]
    Unavailable,
    None,
    /// The user gave it one.
    Given,
    /// It is breve's own, which can be changed but not taken away.
    Own,
}

/// A file is found again by its name, so it takes no place among the favorites and has no alias.
const FILE: [Action; 6] = [
    Action::OpenFile,
    Action::PreviewFile,
    Action::OpenFileLocation,
    Action::CopyFile,
    Action::CopyPath,
    Action::LeaveFolderOut,
];

/// The actions that apply to `entry`.
pub fn actions(entry: &Entry, facts: Facts) -> Vec<Action> {
    if entry.kind == Kind::File {
        let shown = |action: &Action| !(facts.is_previewed && *action == Action::PreviewFile);
        return FILE.into_iter().filter(shown).collect();
    }
    let mut actions = vec![primary(entry.kind)];
    if entry.kind == Kind::App {
        actions.extend((0..entry.quick.len()).map(Action::Quick));
        if facts.can_elevate {
            actions.push(Action::RunAsAdministrator);
        }
        if entry.path.is_some() {
            actions.push(Action::OpenFileLocation);
        }
    }
    actions.push(if facts.favorite {
        Action::RemoveFavorite
    } else {
        Action::AddFavorite
    });
    if facts.favorite {
        if !facts.first_favorite {
            actions.push(Action::MoveUpFavorite);
        }
        if !facts.last_favorite {
            actions.push(Action::MoveDownFavorite);
        }
    }
    actions.push(Action::SetAlias);
    if facts.has_alias {
        actions.push(Action::RemoveAlias);
    }
    match facts.shortcut {
        Shortcut::Unavailable => {}
        Shortcut::None | Shortcut::Own => actions.push(Action::SetShortcut),
        Shortcut::Given => actions.extend([Action::SetShortcut, Action::RemoveShortcut]),
    }
    if entry.kind == Kind::App {
        actions.push(Action::CopyPath);
    }
    actions
}

/// What can be done with the calculator's answer: Swap Units only where it is a conversion.
pub fn calculator(swappable: bool, query: &str) -> Vec<Action> {
    let mut actions = vec![
        Action::CopyAnswer,
        Action::CopyQuestion,
        Action::PutAnswerInSearch,
    ];
    if swappable {
        actions.push(Action::SwapUnits);
    }
    actions.push(Action::ShowHistory);
    retain_matching(actions, &[], query)
}

/// The applicable actions every word of `query` finds in the label, ignoring case.
pub fn matching(entry: &Entry, facts: Facts, query: &str) -> Vec<Action> {
    retain_matching(actions(entry, facts), &entry.quick, query)
}

fn retain_matching(actions: Vec<Action>, quick: &[String], query: &str) -> Vec<Action> {
    let query = query.to_lowercase();
    actions
        .into_iter()
        .filter(|action| {
            let label = action.label(quick).to_lowercase();
            query.split_whitespace().all(|word| label.contains(word))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const ELEVATES: Facts = Facts {
        is_previewed: false,
        favorite: false,
        first_favorite: false,
        last_favorite: false,
        can_elevate: true,
        has_alias: false,
        shortcut: Shortcut::Unavailable,
    };

    fn entry(kind: Kind, path: Option<PathBuf>) -> Entry {
        Entry {
            id: "entry".into(),
            name: "Entry".into(),
            kind,
            path,
            quick: Vec::new(),
        }
    }

    #[test]
    fn an_app_with_a_path_has_the_apps_actions() {
        let entry = entry(Kind::App, Some(PathBuf::from(r"C:\Apps\entry.exe")));
        assert_eq!(
            actions(&entry, ELEVATES),
            [
                Action::OpenApplication,
                Action::RunAsAdministrator,
                Action::OpenFileLocation,
                Action::AddFavorite,
                Action::SetAlias,
                Action::CopyPath,
            ]
        );
    }

    #[test]
    fn a_packaged_app_has_no_file_location_but_still_has_copy_path() {
        let entry = entry(Kind::App, None);
        let got = actions(&entry, ELEVATES);
        assert!(!got.contains(&Action::OpenFileLocation));
        assert!(got.contains(&Action::CopyPath));
    }

    #[test]
    fn a_command_or_page_has_no_shell_actions() {
        let command = entry(Kind::Command, None);
        assert_eq!(
            actions(&command, ELEVATES),
            [Action::RunCommand, Action::AddFavorite, Action::SetAlias]
        );
        let page = entry(Kind::Page, None);
        assert_eq!(
            actions(&page, ELEVATES),
            [Action::OpenPage, Action::AddFavorite, Action::SetAlias]
        );
    }

    #[test]
    fn an_apps_quick_actions_follow_open_and_are_found_by_name() {
        let mut entry = entry(Kind::App, None);
        entry.quick = vec!["New Window".into(), "New Private Window".into()];
        let got = actions(&entry, Facts::default());
        assert_eq!(
            got[..3],
            [Action::OpenApplication, Action::Quick(0), Action::Quick(1)]
        );
        assert_eq!(Action::Quick(1).label(&entry.quick), "New Private Window");
        assert_eq!(
            matching(&entry, Facts::default(), "private"),
            [Action::Quick(1)]
        );
    }

    #[test]
    fn no_run_as_administrator_where_the_system_cannot_elevate() {
        let entry = entry(
            Kind::App,
            Some(PathBuf::from("/usr/share/applications/a.desktop")),
        );
        let got = actions(&entry, Facts::default());
        assert!(!got.contains(&Action::RunAsAdministrator));
        assert!(got.contains(&Action::OpenFileLocation));
    }

    #[test]
    fn favorite_moves_only_where_it_can_move() {
        let entry = entry(Kind::App, None);
        let favorite = Facts {
            favorite: true,
            ..ELEVATES
        };
        let got = actions(&entry, favorite);
        assert_eq!(
            got,
            [
                Action::OpenApplication,
                Action::RunAsAdministrator,
                Action::RemoveFavorite,
                Action::MoveUpFavorite,
                Action::MoveDownFavorite,
                Action::SetAlias,
                Action::CopyPath,
            ]
        );
        let first = Facts {
            first_favorite: true,
            ..favorite
        };
        assert!(!actions(&entry, first).contains(&Action::MoveUpFavorite));
        let last = Facts {
            last_favorite: true,
            ..favorite
        };
        assert!(!actions(&entry, last).contains(&Action::MoveDownFavorite));
    }

    #[test]
    fn only_what_the_user_gave_can_be_taken_away() {
        let command = entry(Kind::Command, None);
        let got = |has_alias, shortcut| {
            let facts = Facts {
                has_alias,
                shortcut,
                ..ELEVATES
            };
            actions(&command, facts).split_off(2)
        };
        let (alias, keys) = (Action::SetAlias, Action::SetShortcut);
        assert_eq!(got(false, Shortcut::Unavailable), [alias]);
        assert_eq!(got(false, Shortcut::None), [alias, keys]);
        assert_eq!(got(false, Shortcut::Own), [alias, keys]);
        assert_eq!(
            got(true, Shortcut::Given),
            [alias, Action::RemoveAlias, keys, Action::RemoveShortcut]
        );
    }

    #[test]
    fn a_search_matches_every_word_in_the_label() {
        let entry = entry(Kind::App, Some(PathBuf::from(r"C:\Apps\entry.exe")));
        assert_eq!(
            matching(&entry, ELEVATES, "FILE open"),
            [Action::OpenFileLocation]
        );
        assert_eq!(
            matching(&entry, ELEVATES, "admin"),
            [Action::RunAsAdministrator]
        );
        assert!(matching(&entry, ELEVATES, "missing").is_empty());
    }

    #[test]
    fn shortcut_hints_are_the_direct_keys() {
        assert_eq!(Action::OpenApplication.keys(), ["\u{21b5}"]);
        assert_eq!(Action::RunAsAdministrator.keys(), ["Ctrl", "\u{21b5}"]);
        assert_eq!(Action::AddFavorite.keys(), ["Ctrl", "Shift", "F"]);
        assert_eq!(Action::MoveUpFavorite.keys(), ["Ctrl", "Shift", "\u{2191}"]);
        assert_eq!(Action::CopyPath.keys(), &["Ctrl", "Shift", "C"]);
    }

    #[test]
    fn the_calculator_swaps_only_a_conversion() {
        assert_eq!(
            calculator(false, ""),
            [
                Action::CopyAnswer,
                Action::CopyQuestion,
                Action::PutAnswerInSearch,
                Action::ShowHistory
            ]
        );
        assert!(calculator(true, "").contains(&Action::SwapUnits));
        assert_eq!(calculator(true, "swap"), [Action::SwapUnits]);
    }
}
