//! Global shortcuts. Wayland gives them through the GlobalShortcuts portal; not yet.

use model::hotkey::{Heard, Hotkey};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    QuickConvert,
    Launcher,
}

pub fn taken(_slot: Slot) -> bool {
    false
}

pub fn arm(_slot: Slot, _hotkey: Option<Hotkey>, _pressed: fn()) {}

pub fn heard() -> async_channel::Receiver<Heard> {
    async_channel::bounded(1).1
}

pub fn record(_on: bool) {}
