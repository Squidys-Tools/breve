//! The notification-area icon. StatusNotifierItem isn't spoken yet, so there is no icon; the
//! notch's own menu still sends its events.

use super::{EVENTS, TrayEvent};

pub fn set_icon(_resource: u16) {}

/// No icon to pop the menu from.
pub fn show_menu() -> bool {
    false
}

pub fn remove() {}

pub(super) fn hold_foreground() {}

pub fn spawn() -> async_channel::Receiver<TrayEvent> {
    let (tx, rx) = async_channel::unbounded();
    if EVENTS.set(tx).is_err() {
        return async_channel::bounded(1).1;
    }
    rx
}
