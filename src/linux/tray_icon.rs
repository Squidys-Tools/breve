//! The notification-area icon. StatusNotifierItem isn't spoken yet, so there is no icon; the
//! notch's own menu still sends its events.

use super::lines::WIDTH;
use super::{EVENTS, TrayEvent, send};
use crate::frame::PEEK;
use crate::os;

pub fn set_icon(_resource: u16) {}

/// The menu, centred under the notch: the pointer's place is the compositor's secret.
pub fn show_menu() -> bool {
    let Some((top_center, _, scale)) = os::cursor_monitor() else {
        return false;
    };
    let at = (
        top_center.0 - (WIDTH * scale / 2.0).round() as i32,
        top_center.1 + (PEEK.1 * scale).round() as i32,
    );
    send(TrayEvent::Menu { at, previous: 0 });
    true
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
