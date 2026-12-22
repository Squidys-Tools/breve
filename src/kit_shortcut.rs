//! A global shortcut breve holds (the launcher's) or a kit owns (the emoji picker's, Magnify's),
//! saved as text in a registry value of its own ("Alt+Space") and registered in its hotkey slot
//! while it is on. Each press carries the window in front then to the UI thread, so what it opens
//! can hand the focus back to it. Quick convert's shortcut is its setting's.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::autostart::RegString;
use crate::log::LogErr;
use crate::os::hotkey::Slot;
use crate::os::{self, hotkey};
use model::hotkey::Hotkey;

pub(crate) struct KitShortcut {
    slot: Slot,
    saved: RegString<'static>,
    default: Hotkey,
    /// Calls [`KitShortcut::press`] on the static it is part of: the hotkey thread takes a plain `fn`.
    pressed: fn(),
    on: AtomicBool,
    presses: Mutex<Option<async_channel::Sender<usize>>>,
}

impl KitShortcut {
    pub(crate) const fn new(
        slot: Slot,
        value: &'static str,
        default: Hotkey,
        pressed: fn(),
    ) -> Self {
        KitShortcut {
            slot,
            saved: RegString::new(r"Software\breve", value),
            default,
            pressed,
            on: AtomicBool::new(false),
            presses: Mutex::new(None),
        }
    }

    /// The shortcut, the default unless changed.
    pub(crate) fn get(&self) -> Hotkey {
        (self.saved.value().as_deref())
            .and_then(Hotkey::parse)
            .unwrap_or(self.default)
    }

    pub(crate) fn set(&self, hotkey: Hotkey) -> os::Result<()> {
        if hotkey == self.default {
            self.saved.remove()?;
        } else {
            self.saved.set(&hotkey.to_string())?;
        }
        if self.is_on() {
            self.arm();
        }
        Ok(())
    }

    /// Whether the shortcut is refused because another app has it, while the kit is on.
    pub(crate) fn taken(&self) -> bool {
        hotkey::taken(self.slot)
    }

    /// Whether the kit is on, so its shortcut is registered.
    pub(crate) fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// Register the shortcut. Its presses, as the window then in front, reach the receiver.
    pub(crate) fn activate(&self) -> async_channel::Receiver<usize> {
        let (sender, receiver) = async_channel::unbounded();
        *self.presses.lock().unwrap_or_else(|err| err.into_inner()) = Some(sender);
        self.on.store(true, Ordering::Relaxed);
        self.arm();
        receiver
    }

    /// Unregister it and drop any press already on its way.
    pub(crate) fn deactivate(&self) {
        self.on.store(false, Ordering::Relaxed);
        self.arm();
        *self.presses.lock().unwrap_or_else(|err| err.into_inner()) = None;
    }

    fn arm(&self) {
        hotkey::arm(self.slot, self.is_on().then(|| self.get()), self.pressed);
    }

    /// On the shortcut's thread: the window in front now, before what it opens takes it.
    pub(crate) fn press(&self) {
        let previous = os::foreground_window().0 as usize;
        let sender = (self.presses.lock().unwrap_or_else(|err| err.into_inner())).clone();
        if let Some(sender) = sender {
            sender.try_send(previous).log_err();
        }
    }
}

/// The shortcut a kit owns in `slot`; None for Quick convert's.
pub(crate) fn of(slot: Slot) -> Option<&'static KitShortcut> {
    match slot {
        Slot::QuickConvert => None,
        Slot::Launcher => Some(&crate::launcher::SHORTCUT),
        Slot::Emoji => Some(&crate::launcher::emoji::SHORTCUT),
        Slot::Magnify => Some(&crate::kits::magnify::SHORTCUT),
        Slot::CopyText => Some(&crate::kits::copy_text::SHORTCUT),
    }
}
