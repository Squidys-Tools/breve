//! The file manager's selection, for Quick convert. Not read on Linux yet.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use model::explorer::Selected;

#[derive(Debug)]
pub enum Unread {
    NotExplorer,
    Failed(String),
}

pub type Trace<'a> = &'a mut dyn FnMut(&str);

pub fn selection(_trace: Trace) -> Result<Selected, Unread> {
    Err(Unread::NotExplorer)
}

/// `--check-selection`: there is nothing to check on Linux yet.
pub fn check() {
    eprintln!("breve: reading the file manager's selection isn't on Linux yet");
}
