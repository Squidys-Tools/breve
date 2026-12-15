//! Magnify's shortcut, saved as text like the launcher's. While the kit is on it is registered in
//! the hotkey's Magnify slot, and each press reaches the kit through the channel `activate` hands out.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::autostart::RegString;
use crate::log::LogErr;
use crate::os::hotkey;
use model::hotkey::{Hotkey, MAGNIFY_DEFAULT};

const SHORTCUT: RegString<'static> = RegString::new(r"Software\breve", "MagnifyShortcut");

static ON: AtomicBool = AtomicBool::new(false);
static PRESSES: Mutex<Option<async_channel::Sender<()>>> = Mutex::new(None);

/// The shortcut, Alt+Shift+M unless changed.
pub(crate) fn shortcut() -> Hotkey {
    (SHORTCUT.value().as_deref())
        .and_then(Hotkey::parse)
        .unwrap_or(MAGNIFY_DEFAULT)
}

pub(crate) fn set_shortcut(hotkey: Hotkey) -> crate::os::Result<()> {
    if hotkey == MAGNIFY_DEFAULT {
        SHORTCUT.remove()?;
    } else {
        SHORTCUT.set(&hotkey.to_string())?;
    }
    if ON.load(Ordering::Relaxed) {
        arm();
    }
    Ok(())
}

/// Whether the shortcut is refused because another app has it, while the kit is on.
pub(crate) fn taken() -> bool {
    hotkey::taken(hotkey::Slot::Magnify)
}

/// Turn the shortcut on. What it presses reach the returned receiver.
pub(super) fn activate() -> async_channel::Receiver<()> {
    let (sender, receiver) = async_channel::unbounded();
    *PRESSES.lock().unwrap_or_else(|err| err.into_inner()) = Some(sender);
    ON.store(true, Ordering::Relaxed);
    arm();
    receiver
}

/// Turn the shortcut off: unregister it and drop any press already on its way.
pub(super) fn deactivate() {
    ON.store(false, Ordering::Relaxed);
    arm();
    *PRESSES.lock().unwrap_or_else(|err| err.into_inner()) = None;
}

fn arm() {
    hotkey::arm(
        hotkey::Slot::Magnify,
        ON.load(Ordering::Relaxed).then(shortcut),
        pressed,
    );
}

/// On the shortcut's thread.
fn pressed() {
    let sender = PRESSES
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone();
    if let Some(sender) = sender {
        sender.try_send(()).log_err();
    }
}
