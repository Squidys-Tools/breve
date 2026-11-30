//! topsy-setup.exe, the nightly's download: it carries the release's topsy.exe, unpacks it into a
//! folder of its own in %TEMP% and runs `topsy.exe --install`, which puts topsy in place for this
//! user and starts it (`src/install.rs`). Nothing to answer and no admin rights; only a failure
//! shows anything.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io;
use std::process::{Command, ExitCode};

use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::{HSTRING, w};

/// The topsy.exe named by `TOPSY_SETUP_PAYLOAD` when this was built; empty without it.
static TOPSY: &[u8] = include_bytes!(env!("TOPSY_PAYLOAD"));

fn main() -> ExitCode {
    match install() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let text = HSTRING::from(format!("topsy couldn't be installed.\n\n{err}"));
            unsafe { MessageBoxW(None, &text, w!("topsy setup"), MB_OK | MB_ICONERROR) };
            ExitCode::FAILURE
        }
    }
}

fn install() -> io::Result<()> {
    if TOPSY.is_empty() {
        return Err(io::Error::other(
            "This setup was built without topsy.exe in it.",
        ));
    }
    let dir = std::env::temp_dir().join(format!("topsy-setup-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let exe = dir.join("topsy.exe");
    let installed =
        std::fs::write(&exe, TOPSY).and_then(|()| Command::new(&exe).arg("--install").status());
    // A folder that can't go yet stays in %TEMP%, which Windows' own cleanup empties.
    drop(std::fs::remove_dir_all(&dir));
    // topsy shows its own failures and still ends with 0, so anything else is a crash.
    let status = installed?;
    if status.success() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "topsy.exe --install ended with {status}."
    )))
}
