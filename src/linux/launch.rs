//! Opening what the launcher lists: an app runs its desktop entry's `Exec` line, detached from
//! breve; anything else opens with its default handler.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::log::LogErr;
use crate::os;
use model::launcher::desktop;
use model::launcher::{Entry, Kind};

pub(crate) fn open(entry: &Entry) {
    in_background(entry, |kind, path| match kind {
        Kind::App => run_app(path),
        Kind::Command => os::open_path(path),
    });
}

/// No elevation from the launcher on Linux: it opens as [`open`] does.
pub(crate) fn open_as_admin(entry: &Entry) {
    open(entry);
}

pub(crate) fn open_location(entry: &Entry) {
    in_background(entry, |_, path| os::show_in_folder(path));
}

fn in_background(entry: &Entry, opener: fn(Kind, &Path) -> bool) {
    let Some(path) = entry.path.clone() else {
        return;
    };
    let kind = entry.kind;
    let spawned = std::thread::Builder::new()
        .name("breve-launch".into())
        .spawn(move || {
            if !opener(kind, &path) {
                eprintln!("breve: could not open {}", path.display());
            }
        });
    if let Err(err) = spawned {
        eprintln!("breve: could not start opening a launcher entry: {err}");
    }
}

/// Run the app `file` describes, and wait for it on this thread so it leaves no zombie.
fn run_app(file: &Path) -> bool {
    let Some(app) = os::apps::read(file) else {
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
