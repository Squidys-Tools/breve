//! The launcher's shortcut, saved as text like Quick convert's. While the kit is on it is
//! registered in the hotkey's Launcher slot; a press carries the window then in front to the UI
//! thread, so the palette can hand the focus back to it.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::autostart::RegString;
use crate::log::LogErr;
use crate::win32::{self, hotkey};
use model::hotkey::{Hotkey, LAUNCHER_DEFAULT};

const SHORTCUT: RegString<'static> = RegString::new(r"Software\breve", "LauncherShortcut");

static ON: AtomicBool = AtomicBool::new(false);
static PRESSES: Mutex<Option<async_channel::Sender<usize>>> = Mutex::new(None);

/// The shortcut, Alt+Space unless changed.
pub(crate) fn shortcut() -> Hotkey {
    (SHORTCUT.value().as_deref())
        .and_then(Hotkey::parse)
        .unwrap_or(LAUNCHER_DEFAULT)
}

pub(crate) fn set_shortcut(hotkey: Hotkey) -> windows::core::Result<()> {
    if hotkey == LAUNCHER_DEFAULT {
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
    hotkey::taken(hotkey::Slot::Launcher)
}

/// Turn the shortcut on. What it presses reach the returned receiver.
pub(crate) fn activate() -> async_channel::Receiver<usize> {
    let (sender, receiver) = async_channel::unbounded();
    *PRESSES.lock().unwrap_or_else(|err| err.into_inner()) = Some(sender);
    ON.store(true, Ordering::Relaxed);
    arm();
    receiver
}

/// Turn the shortcut off: unregister it and drop any press already on its way.
pub(crate) fn deactivate() {
    ON.store(false, Ordering::Relaxed);
    arm();
    *PRESSES.lock().unwrap_or_else(|err| err.into_inner()) = None;
}

fn arm() {
    hotkey::arm(
        hotkey::Slot::Launcher,
        ON.load(Ordering::Relaxed).then(shortcut),
        pressed,
    );
}

/// On the shortcut's thread: the window in front now, before the palette takes it.
fn pressed() {
    let previous = win32::foreground_window().0 as usize;
    let sender = PRESSES
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone();
    if let Some(sender) = sender {
        sender.try_send(previous).log_err();
    }
}
