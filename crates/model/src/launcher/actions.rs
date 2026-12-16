//! The launcher's actions panel: what can be done with an entry, the keys that do it without
//! the panel, and which actions a search in the panel leaves.

use super::{Entry, Kind};

/// Something to do with a launcher entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    OpenApplication,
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
            Action::RunCommand => "Run Command",
            Action::OpenPage => "Open",
            Action::RunAsAdministrator => "Run as Administrator",
            Action::OpenFileLocation => "Open File Location",
            Action::AddFavorite => "Add to Favorites",
            Action::RemoveFavorite => "Remove from Favorites",
            Action::MoveUpFavorite => "Move Up in Favorites",
            Action::MoveDownFavorite => "Move Down in Favorites",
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
            Action::OpenApplication | Action::RunCommand | Action::OpenPage => &["\u{21b5}"],
            Action::RunAsAdministrator => &["Ctrl", "\u{21b5}"],
            Action::OpenFileLocation | Action::CopyPath | Action::Quick(_) => &[],
            Action::AddFavorite | Action::RemoveFavorite => &["Ctrl", "Shift", "F"],
            Action::MoveUpFavorite => &["Ctrl", "Shift", "\u{2191}"],
            Action::MoveDownFavorite => &["Ctrl", "Shift", "\u{2193}"],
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
    }
}

/// The actions that apply to `entry`. The favorite moves are in it only where it is a favorite
/// and not already at that end of the favorites; Run as Administrator only where the system can
/// elevate an app.
pub fn actions(
    entry: &Entry,
    favorite: bool,
    is_first_favorite: bool,
    is_last_favorite: bool,
    can_elevate: bool,
) -> Vec<Action> {
    let mut actions = vec![primary(entry.kind)];
    if entry.kind == Kind::App {
        actions.extend((0..entry.quick.len()).map(Action::Quick));
        if can_elevate {
            actions.push(Action::RunAsAdministrator);
        }
        if entry.path.is_some() {
            actions.push(Action::OpenFileLocation);
        }
    }
    actions.push(if favorite {
        Action::RemoveFavorite
    } else {
        Action::AddFavorite
    });
    if favorite {
        if !is_first_favorite {
            actions.push(Action::MoveUpFavorite);
        }
        if !is_last_favorite {
            actions.push(Action::MoveDownFavorite);
        }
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
pub fn matching(
    entry: &Entry,
    favorite: bool,
    is_first_favorite: bool,
    is_last_favorite: bool,
    can_elevate: bool,
    query: &str,
) -> Vec<Action> {
    let listed = actions(
        entry,
        favorite,
        is_first_favorite,
        is_last_favorite,
        can_elevate,
    );
    retain_matching(listed, &entry.quick, query)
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
            actions(&entry, false, false, false, true),
            [
                Action::OpenApplication,
                Action::RunAsAdministrator,
                Action::OpenFileLocation,
                Action::AddFavorite,
                Action::CopyPath,
            ]
        );
    }

    #[test]
    fn a_packaged_app_has_no_file_location_but_still_has_copy_path() {
        let entry = entry(Kind::App, None);
        let got = actions(&entry, false, false, false, true);
        assert!(!got.contains(&Action::OpenFileLocation));
        assert!(got.contains(&Action::CopyPath));
    }

    #[test]
    fn a_command_or_page_has_no_shell_actions() {
        let command = entry(Kind::Command, None);
        assert_eq!(
            actions(&command, false, false, false, true),
            [Action::RunCommand, Action::AddFavorite]
        );
        let page = entry(Kind::Page, None);
        assert_eq!(
            actions(&page, false, false, false, true),
            [Action::OpenPage, Action::AddFavorite]
        );
    }

    #[test]
    fn an_apps_quick_actions_follow_open_and_are_found_by_name() {
        let mut entry = entry(Kind::App, None);
        entry.quick = vec!["New Window".into(), "New Private Window".into()];
        let got = actions(&entry, false, false, false, false);
        assert_eq!(
            got[..3],
            [Action::OpenApplication, Action::Quick(0), Action::Quick(1)]
        );
        assert_eq!(Action::Quick(1).label(&entry.quick), "New Private Window");
        assert_eq!(
            matching(&entry, false, false, false, false, "private"),
            [Action::Quick(1)]
        );
    }

    #[test]
    fn no_run_as_administrator_where_the_system_cannot_elevate() {
        let entry = entry(
            Kind::App,
            Some(PathBuf::from("/usr/share/applications/a.desktop")),
        );
        let got = actions(&entry, false, false, false, false);
        assert!(!got.contains(&Action::RunAsAdministrator));
        assert!(got.contains(&Action::OpenFileLocation));
    }

    #[test]
    fn favorite_moves_only_where_it_can_move() {
        let entry = entry(Kind::App, None);
        let got = actions(&entry, true, false, false, true);
        assert_eq!(
            got,
            [
                Action::OpenApplication,
                Action::RunAsAdministrator,
                Action::RemoveFavorite,
                Action::MoveUpFavorite,
                Action::MoveDownFavorite,
                Action::CopyPath,
            ]
        );
        assert!(!actions(&entry, true, true, false, true).contains(&Action::MoveUpFavorite));
        assert!(!actions(&entry, true, false, true, true).contains(&Action::MoveDownFavorite));
    }

    #[test]
    fn a_search_matches_every_word_in_the_label() {
        let entry = entry(Kind::App, Some(PathBuf::from(r"C:\Apps\entry.exe")));
        assert_eq!(
            matching(&entry, false, false, false, true, "FILE open"),
            [Action::OpenFileLocation]
        );
        assert_eq!(
            matching(&entry, false, false, false, true, "admin"),
            [Action::RunAsAdministrator]
        );
        assert!(matching(&entry, false, false, false, true, "missing").is_empty());
    }

    #[test]
    fn shortcut_hints_are_the_direct_keys() {
        assert_eq!(Action::OpenApplication.keys(), ["\u{21b5}"]);
        assert_eq!(Action::RunAsAdministrator.keys(), ["Ctrl", "\u{21b5}"]);
        assert_eq!(Action::AddFavorite.keys(), ["Ctrl", "Shift", "F"]);
        assert_eq!(Action::MoveUpFavorite.keys(), ["Ctrl", "Shift", "\u{2191}"]);
        assert!(Action::CopyPath.keys().is_empty());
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
