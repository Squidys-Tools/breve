//! Opening what the launcher lists: an app runs its desktop entry's `Exec` line, detached from
//! breve, and its location opens in the file manager.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::log::LogErr;
use crate::os;
use model::launcher::desktop;
use model::launcher::{Entry, Kind};

/// The launcher runs apps as the user: there is no one elevation every desktop answers.
pub const CAN_ELEVATE: bool = false;

/// Run the app. `elevated` is never asked for here, since [`CAN_ELEVATE`] is false.
pub(crate) fn open(entry: &Entry, _elevated: bool) {
    match entry.kind {
        Kind::App => in_background(entry, run_app),
        Kind::Command | Kind::Page => {
            eprintln!(
                "breve: the launcher's view opens its own commands: {}",
                entry.id
            );
        }
    }
}

pub(crate) fn open_location(entry: &Entry) {
    in_background(entry, os::show_in_folder);
}

fn in_background(entry: &Entry, opener: fn(&Path) -> bool) {
    let Some(path) = entry.path.clone() else {
        return;
    };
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

/// Run the app `file` describes, and wait for it on this thread so it leaves no zombie.
fn run_app(file: &Path) -> bool {
    let Some(app) = super::apps::read(file) else {
        return false;
    };
    let entry = file.to_string_lossy();
    let line = desktop::command_line(&app.exec, &app.name, app.icon.as_deref(), &entry);
    let Some((program, args)) = line.split_first() else {
        return false;
    };
    let mut command = Command::new(program);
    command
        .args(args)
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
