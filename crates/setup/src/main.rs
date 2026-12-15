//! breve-setup.exe, the nightly's download: it carries the release's breve.exe, unpacks it into a
//! folder of its own in %TEMP% and runs `breve.exe --install`, which puts breve in place for this
//! user and starts it (`src/install.rs`). Nothing to answer and no admin rights; only a failure
//! shows anything.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
use std::io;
#[cfg(windows)]
use std::process::{Command, ExitCode};

#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
#[cfg(windows)]
use windows::core::{HSTRING, w};

/// The breve.exe named by `BREVE_SETUP_PAYLOAD` when this was built; empty without it.
#[cfg(windows)]
static BREVE: &[u8] = include_bytes!(env!("BREVE_PAYLOAD"));

#[cfg(windows)]
fn main() -> ExitCode {
    match install() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let text = HSTRING::from(format!("Breve couldn't be installed.\n\n{err}"));
            unsafe { MessageBoxW(None, &text, w!("Breve setup"), MB_OK | MB_ICONERROR) };
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn install() -> io::Result<()> {
    if BREVE.is_empty() {
        return Err(io::Error::other(
            "This setup was built without breve.exe in it.",
        ));
    }
    let dir = std::env::temp_dir().join(format!("breve-setup-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let exe = dir.join("breve.exe");
    let installed =
        std::fs::write(&exe, BREVE).and_then(|()| Command::new(&exe).arg("--install").status());
    // A folder that can't go yet stays in %TEMP%, which Windows' own cleanup empties.
    drop(std::fs::remove_dir_all(&dir));
    // breve shows its own failures and still ends with 0, so anything else is a crash.
    let status = installed?;
    if status.success() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "breve.exe --install ended with {status}."
    )))
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("breve-setup installs breve on Windows only.");
    std::process::ExitCode::FAILURE
}
