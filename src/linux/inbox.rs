//! What a second launch hands the breve already running. No inbox on Linux yet: every launch
//! runs on its own.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use std::path::PathBuf;

use crate::command::Command;

#[derive(Debug, PartialEq)]
pub enum Delivery {
    Paths(Vec<PathBuf>),
    Show,
    Quit,
    Command(Command),
}

pub fn hand_off(_paths: &[PathBuf]) -> bool {
    false
}

pub fn show() -> bool {
    false
}

pub fn command(_words: &[String]) -> bool {
    false
}

pub fn spawn() -> async_channel::Receiver<Delivery> {
    async_channel::bounded(1).1
}
