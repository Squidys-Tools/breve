//! The files Quick convert's shortcut is for. No file manager tells another program what is
//! selected in it: its own menu hands breve the files (`file_menus`), and the shortcut takes the
//! ones last copied.

use std::path::PathBuf;

use model::explorer::Selected;

#[derive(Debug)]
pub enum Unread {
    NotExplorer,
    #[expect(
        dead_code,
        reason = "nothing is read here that can fail; shared code matches on it"
    )]
    Failed(String),
}

pub type Trace<'a> = &'a mut dyn FnMut(&str);

pub fn selection(_trace: Trace) -> Result<Selected, Unread> {
    Err(Unread::NotExplorer)
}

/// The files on the clipboard, none if something else is. Waits for the app they were copied in:
/// not for the UI thread.
pub fn copied() -> Vec<PathBuf> {
    super::clipboard::current_files().unwrap_or_default()
}

/// `--check-selection`: what the shortcut would take.
pub fn check() {
    println!("copied: {:?}", copied());
}
