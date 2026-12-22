//! Which open window a shortcut to an app brings forward instead of starting the app again.

use std::path::{Path, PathBuf};

use super::Entry;

/// An open window, as far as the system says whose it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Open {
    pub id: usize,
    /// The program that made it.
    pub program: Option<PathBuf>,
    /// Its app's id, spelled as [`Entry::id`].
    pub app: Option<String>,
}

/// The window of `entry` to bring forward out of `open`, most recently used first: the last one
/// used, or with one of them already in `front` the one used longest ago, so pressing again goes
/// round them all. None where it has no window, or none that is surely its own.
pub fn window(
    entry: &Entry,
    entries: &[Entry],
    open: &[Open],
    front: Option<usize>,
) -> Option<usize> {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let is_program =
        |path: &Path, program: &Path| same(&path.to_string_lossy(), &program.to_string_lossy());
    // Several entries can start one program with different arguments (the consoles mmc.exe opens),
    // and its windows don't say which one they are.
    let alone = entry.path.as_deref().filter(|path| {
        !entries.iter().any(|other| {
            other.id != entry.id
                && (other.path.as_deref()).is_some_and(|other| is_program(other, path))
        })
    });
    let ours: Vec<usize> = (open.iter())
        .filter(|window| match &window.app {
            Some(app) if same(app, &entry.id) => true,
            Some(app) if entries.iter().any(|entry| same(app, &entry.id)) => false,
            Some(_) | None => (alone.zip(window.program.as_deref()))
                .is_some_and(|(path, program)| is_program(path, program)),
        })
        .map(|window| window.id)
        .collect();
    match front.is_some_and(|front| ours.contains(&front)) {
        true => ours.last(),
        false => ours.first(),
    }
    .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::Kind;

    fn app(id: &str, path: Option<&str>) -> Entry {
        Entry {
            id: id.into(),
            name: id.into(),
            kind: Kind::App,
            path: path.map(PathBuf::from),
            quick: Vec::new(),
        }
    }

    fn open(id: usize, program: Option<&str>, app: Option<&str>) -> Open {
        Open {
            id,
            program: program.map(PathBuf::from),
            app: app.map(str::to_owned),
        }
    }

    #[test]
    fn the_last_used_window_comes_forward_then_each_of_the_others() {
        let code = app("Code", Some(r"C:\Apps\Code.exe"));
        let entries = [code.clone(), app("Other", Some(r"C:\Apps\Other.exe"))];
        let windows = [
            open(1, Some(r"C:\Apps\Other.exe"), None),
            open(2, Some(r"c:\apps\code.EXE"), None),
            open(3, Some(r"C:\Apps\Code.exe"), None),
        ];
        assert_eq!(window(&code, &entries, &windows, Some(1)), Some(2));
        let front = [2, 3, 4].map(|id| open(id, Some(r"C:\Apps\Code.exe"), None));
        assert_eq!(window(&code, &entries, &front, Some(2)), Some(4));
        assert_eq!(window(&code, &entries, &windows[..2], Some(2)), Some(2));
        assert_eq!(window(&code, &entries, &windows[..1], Some(1)), None);
    }

    #[test]
    fn an_app_is_known_by_its_id_whatever_program_draws_it() {
        let terminal = app("Terminal_8wek!App", None);
        let entries = [terminal.clone()];
        let host = Some(r"C:\Windows\Host.exe");
        let windows = [
            open(1, host, None),
            open(2, host, Some("terminal_8WEK!App")),
        ];
        assert_eq!(window(&terminal, &entries, &windows, None), Some(2));
    }

    #[test]
    fn a_program_two_entries_start_is_not_guessed_at() {
        let console = Some(r"C:\Windows\mmc.exe");
        let events = app("Events", console);
        let entries = [events.clone(), app("Services", console)];
        assert_eq!(
            window(&events, &entries, &[open(1, console, None)], None),
            None
        );
    }

    #[test]
    fn a_window_that_says_it_is_another_app_is_that_apps() {
        let browser = app("Browser", Some(r"C:\browser.exe"));
        let entries = [browser.clone(), app("Mail", Some(r"C:\proxy.exe"))];
        let mail = [open(1, Some(r"C:\browser.exe"), Some("Mail"))];
        assert_eq!(window(&browser, &entries, &mail, None), None);
        let unknown = [open(1, Some(r"C:\browser.exe"), Some("Browser.Profile1"))];
        assert_eq!(window(&browser, &entries, &unknown, None), Some(1));
    }
}
