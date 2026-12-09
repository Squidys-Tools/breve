//! Opening what the launcher lists. ShellExecute and Explorer pump messages, so every action
//! returns immediately and does its shell work on a thread of its own.

use std::path::PathBuf;

use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

use crate::log::LogErr;
use crate::win32;
use model::launcher::{Entry, Kind};

/// Open the app as a click in the Start menu does, and let it take the foreground.
pub(crate) fn open(entry: &Entry) {
    if !app(entry) {
        return;
    }
    allow_foreground();
    let id = entry.id.clone();
    let name = entry.name.clone();
    spawn(format!("open {name}"), move || {
        execute(Target::App(id), Verb::Open, &name);
    });
}

/// The same, elevated (UAC prompt). Uses the shortcut's target `path` when there is one,
/// else the AppsFolder item.
pub(crate) fn open_as_admin(entry: &Entry) {
    if !app(entry) {
        return;
    }
    allow_foreground();
    let target = match entry.path.clone() {
        Some(path) => Target::File(path),
        None => Target::App(entry.id.clone()),
    };
    let name = entry.name.clone();
    spawn(format!("open {name} as administrator"), move || {
        execute(target, Verb::RunAs, &name);
    });
}

/// Explorer at the shortcut's target, selected. Does nothing without a path.
pub(crate) fn open_location(entry: &Entry) {
    let Some(path) = entry.path.clone() else {
        return;
    };
    allow_foreground();
    let name = entry.name.clone();
    spawn(format!("open {name}'s location"), move || {
        if !win32::show_in_folder(&path) {
            eprintln!("breve: could not show {} in Explorer", path.display());
        }
    });
}

fn app(entry: &Entry) -> bool {
    match entry.kind {
        Kind::App => true,
        Kind::Command => {
            eprintln!(
                "breve: the launcher's view opens its own commands: {}",
                entry.id
            );
            false
        }
    }
}

fn allow_foreground() {
    // The launcher has the foreground when this is called; the window it opens may take it.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) }.log_err();
}

enum Target {
    App(String),
    File(PathBuf),
}

enum Verb {
    Open,
    RunAs,
}

fn spawn(what: String, work: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("breve-launcher-open".into())
        .spawn(work);
    if let Err(err) = spawned {
        eprintln!("breve: could not start a thread to {what}: {err}");
    }
}

fn execute(target: Target, verb: Verb, name: &str) {
    let file = match target {
        Target::App(id) => HSTRING::from(format!("shell:AppsFolder\\{id}")),
        Target::File(path) => HSTRING::from(path.as_os_str()),
    };
    let verb = match verb {
        Verb::Open => PCWSTR::null(),
        Verb::RunAs => w!("runas"),
    };
    win32::with_com(COINIT_APARTMENTTHREADED, || {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_FLAG_NO_UI,
            lpVerb: verb,
            lpFile: PCWSTR(file.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: the shell copies `file` and `verb` during this synchronous call.
        if let Err(err) = unsafe { ShellExecuteExW(&mut info) } {
            eprintln!("breve: could not open {name}: {err}");
        }
    });
}
