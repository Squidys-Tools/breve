//! Blip (<https://blip.net>), which has no API: its app takes the files to send on its command line,
//! and hands them to the Blip already running. Its desktop entry doesn't say so.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;

use super::{apps, launch};
use model::launcher::Launch;

/// Blip's desktop file, the same from Flathub and from its own download.
const ENTRY: &str = "net.blip.Blip.desktop";

pub fn is_installed() -> bool {
    apps::desktop_file(ENTRY).is_some()
}

/// Hand `paths` to Blip, whose own window asks who gets them. Waits until a Blip started by it is
/// quit: call it from a thread of its own.
pub fn send(paths: &[PathBuf]) -> io::Result<()> {
    let entry = apps::desktop_file(ENTRY).ok_or(io::ErrorKind::NotFound)?;
    let files: Vec<OsString> = (paths.iter())
        .map(|path| {
            let mut argument = OsString::from("--file=");
            argument.push(path);
            argument
        })
        .collect();
    if launch::run_app(&entry, Launch::Normal, &files) {
        Ok(())
    } else {
        Err(io::Error::other("its app did not start"))
    }
}
