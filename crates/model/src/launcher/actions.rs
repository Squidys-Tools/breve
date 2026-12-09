//! The launcher's actions panel: what can be done with an entry, the keys that do it without
//! the panel, and which actions a search in the panel leaves.

use super::{Entry, Kind};

/// Something to do with a launcher entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    OpenApplication,
    RunCommand,
    RunAsAdministrator,
    OpenFileLocation,
    AddFavorite,
    RemoveFavorite,
    MoveUpFavorite,
    MoveDownFavorite,
    CopyPath,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::OpenApplication => "Open Application",
            Action::RunCommand => "Run Command",
            Action::RunAsAdministrator => "Run as Administrator",
            Action::OpenFileLocation => "Open File Location",
            Action::AddFavorite => "Add to Favorites",
            Action::RemoveFavorite => "Remove from Favorites",
            Action::MoveUpFavorite => "Move Up in Favorites",
            Action::MoveDownFavorite => "Move Down in Favorites",
            Action::CopyPath => "Copy Path",
        }
    }

    /// The keys that do it from the list, as the panel shows them; empty where it has none.
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Action::OpenApplication | Action::RunCommand => &["\u{21b5}"],
            Action::RunAsAdministrator => &["Ctrl", "\u{21b5}"],
            Action::OpenFileLocation | Action::CopyPath => &[],
            Action::AddFavorite | Action::RemoveFavorite => &["Ctrl", "Shift", "F"],
            Action::MoveUpFavorite => &["Ctrl", "Shift", "\u{2191}"],
            Action::MoveDownFavorite => &["Ctrl", "Shift", "\u{2193}"],
        }
    }
}

/// The actions that apply to `entry`. The favorite moves are in it only where it is a favorite
/// and not already at that end of the favorites.
pub fn actions(
    entry: &Entry,
    favorite: bool,
    is_first_favorite: bool,
    is_last_favorite: bool,
) -> Vec<Action> {
    let mut actions = Vec::new();
    match entry.kind {
        Kind::App => {
            actions.push(Action::OpenApplication);
            actions.push(Action::RunAsAdministrator);
            if entry.path.is_some() {
                actions.push(Action::OpenFileLocation);
            }
        }
        Kind::Command => actions.push(Action::RunCommand),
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

/// The applicable actions every word of `query` finds in the label, ignoring case.
pub fn matching(
    entry: &Entry,
    favorite: bool,
    is_first_favorite: bool,
    is_last_favorite: bool,
    query: &str,
) -> Vec<Action> {
    let query = query.to_lowercase();
    actions(entry, favorite, is_first_favorite, is_last_favorite)
        .into_iter()
        .filter(|action| {
            let label = action.label().to_lowercase();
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
        }
    }

    #[test]
    fn an_app_with_a_path_has_the_apps_actions() {
        let entry = entry(Kind::App, Some(PathBuf::from(r"C:\Apps\entry.exe")));
        assert_eq!(
            actions(&entry, false, false, false),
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
        let got = actions(&entry, false, false, false);
        assert!(!got.contains(&Action::OpenFileLocation));
        assert!(got.contains(&Action::CopyPath));
    }

    #[test]
    fn a_command_has_no_shell_actions() {
        let entry = entry(Kind::Command, None);
        assert_eq!(
            actions(&entry, false, false, false),
            [Action::RunCommand, Action::AddFavorite]
        );
    }

    #[test]
    fn favorite_moves_only_where_it_can_move() {
        let entry = entry(Kind::App, None);
        let got = actions(&entry, true, false, false);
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
        assert!(!actions(&entry, true, true, false).contains(&Action::MoveUpFavorite));
        assert!(!actions(&entry, true, false, true).contains(&Action::MoveDownFavorite));
    }

    #[test]
    fn a_search_matches_every_word_in_the_label() {
        let entry = entry(Kind::App, Some(PathBuf::from(r"C:\Apps\entry.exe")));
        assert_eq!(
            matching(&entry, false, false, false, "FILE open"),
            [Action::OpenFileLocation]
        );
        assert_eq!(
            matching(&entry, false, false, false, "admin"),
            [Action::RunAsAdministrator]
        );
        assert!(matching(&entry, false, false, false, "missing").is_empty());
    }

    #[test]
    fn shortcut_hints_are_the_direct_keys() {
        assert_eq!(Action::OpenApplication.keys(), ["\u{21b5}"]);
        assert_eq!(Action::RunAsAdministrator.keys(), ["Ctrl", "\u{21b5}"]);
        assert_eq!(Action::AddFavorite.keys(), ["Ctrl", "Shift", "F"]);
        assert_eq!(Action::MoveUpFavorite.keys(), ["Ctrl", "Shift", "\u{2191}"]);
        assert!(Action::CopyPath.keys().is_empty());
    }
}
