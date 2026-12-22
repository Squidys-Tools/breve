//! Opening what the launcher lists. ShellExecute and Explorer pump messages, so every action
//! returns immediately and does its shell work on a thread of its own.

use std::path::PathBuf;

use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

use crate::log::LogErr;
use crate::os;
use model::launcher::{Entry, Kind, Launch};

/// Windows can open an app elevated, through UAC.
pub const CAN_ELEVATE: bool = true;

/// Open the app as a click in the Start menu does, and let it take the foreground. Elevated, it
/// opens as administrator: the shortcut's target `path` when there is one, else the AppsFolder
/// item. Start's apps have no quick actions.
pub(crate) fn open(entry: &Entry, how: Launch) {
    if !app(entry) {
        return;
    }
    let (target, verb) = match (how, entry.path.clone()) {
        (Launch::Elevated, Some(path)) => (Target::File(path), Verb::RunAs),
        (Launch::Elevated, None) => (Target::App(entry.id.clone()), Verb::RunAs),
        (Launch::Normal, _) => (Target::App(entry.id.clone()), Verb::Open),
        (Launch::Quick(_), _) => {
            eprintln!("breve: {} has no quick actions on Windows", entry.name);
            return;
        }
    };
    allow_foreground();
    let name = entry.name.clone();
    spawn(format!("open {name}"), move || execute(target, verb, &name));
}

/// Explorer at the shortcut's target, selected. Does nothing without a path.
pub(crate) fn open_location(entry: &Entry) {
    let Some(path) = entry.path.clone() else {
        return;
    };
    allow_foreground();
    let name = entry.name.clone();
    spawn(format!("open {name}'s location"), move || {
        if !os::show_in_folder(&path) {
            eprintln!("breve: could not show {} in Explorer", path.display());
        }
    });
}

/// Open a file or folder as a double-click in Explorer does, and let its app take the foreground.
pub(crate) fn open_file(path: PathBuf) {
    allow_foreground();
    spawn("open a file".to_owned(), move || {
        if !os::open_path(&path) {
            eprintln!("breve: could not open {}", path.display());
        }
    });
}

fn app(entry: &Entry) -> bool {
    match entry.kind {
        Kind::App => true,
        Kind::Command | Kind::Page | Kind::File => {
            eprintln!("breve: not an app: {}", entry.id);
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
    os::with_sta(|| {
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
