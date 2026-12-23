//! Opening what the launcher lists: an app runs its desktop entry's `Exec` line (or a desktop
//! action's), detached from breve and in a terminal when it asks for one, and its location opens
//! in the file manager.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::log::LogErr;
use crate::os;
use model::launcher::desktop;
use model::launcher::{Entry, Kind, Launch};

/// The launcher runs apps as the user: there is no one elevation every desktop answers.
pub const CAN_ELEVATE: bool = false;

/// Run the app, or its quick action; one for a terminal runs in the user's terminal. Elevated is
/// never asked for here, since [`CAN_ELEVATE`] is false, and runs it as the user.
pub(crate) fn open(entry: &Entry, how: Launch) {
    match entry.kind {
        Kind::App => in_background(entry, move |file| run_app(file, how, &[])),
        Kind::Command | Kind::Page | Kind::File => {
            eprintln!("breve: not an app: {}", entry.id);
        }
    }
}

pub(crate) fn open_location(entry: &Entry) {
    in_background(entry, os::show_in_folder);
}

/// Open a file or folder with the app the desktop has for it.
pub(crate) fn open_file(path: PathBuf) {
    spawn(path, os::open_path);
}

fn in_background(entry: &Entry, opener: impl FnOnce(&Path) -> bool + Send + 'static) {
    if let Some(path) = entry.path.clone() {
        spawn(path, opener);
    }
}

fn spawn(path: PathBuf, opener: impl FnOnce(&Path) -> bool + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("breve-launch".into())
        .spawn(move || {
            if !opener(&path) {
                eprintln!("breve: could not open {}", path.display());
            }
        });
    if let Err(err) = spawned {
        eprintln!("breve: could not start opening a launcher entry: {err}");
    }
}

/// Run the app `file` describes, with `extra` arguments after its own, and wait for it on this thread so it leaves no zombie.
pub(super) fn run_app(file: &Path, how: Launch, extra: &[OsString]) -> bool {
    let Some(app) = super::apps::read(file) else {
        return false;
    };
    let exec = match how {
        Launch::Normal | Launch::Elevated => &app.exec,
        Launch::Quick(at) => match app.actions.get(at) {
            Some(action) => &action.exec,
            None => return false,
        },
    };
    let entry = file.to_string_lossy();
    let mut line = desktop::command_line(exec, &app.name, app.icon.as_deref(), &entry);
    if app.terminal {
        let Some(terminal) = terminal() else {
            eprintln!("breve: no terminal to run {} in", app.name);
            return false;
        };
        line = desktop::in_terminal(&terminal, line);
    }
    let Some((program, args)) = line.split_first() else {
        return false;
    };
    let mut command = Command::new(program);
    command
        .args(args)
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = app.dir.map(PathBuf::from).filter(|dir| dir.is_dir()) {
        command.current_dir(dir);
    }
    match command.spawn() {
        Ok(mut child) => {
            child.wait().log_err();
            true
        }
        Err(err) => {
            eprintln!("breve: could not run {program}: {err}");
            false
        }
    }
}

/// `$TERMINAL`, else the first of the usual terminals on `PATH`.
fn terminal() -> Option<String> {
    if let Some(terminal) = std::env::var("TERMINAL")
        .ok()
        .filter(|name| !name.is_empty())
    {
        return Some(terminal);
    }
    let path = std::env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    desktop::TERMINALS
        .into_iter()
        .find(|name| dirs.iter().any(|dir| dir.join(name).is_file()))
        .map(str::to_owned)
}
