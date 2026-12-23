//! Global shortcuts, through the GlobalShortcuts portal (`shortcuts`). The desktop owns the keys:
//! a slot's shortcut is offered once, the first time its feature turns on, as the suggested
//! keys, and the user may pick others there. Turning the feature off only stops answering.
//! Recording keys needs the keyboard outside breve's windows, which Wayland doesn't give.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use super::shortcuts::{self, Binding, Shortcut};
use model::hotkey::{Heard, Hotkey, Mods};
use model::launcher::bindings::Bound as Entry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    QuickConvert,
    Launcher,
    Emoji,
    Magnify,
    CopyText,
    Sound,
}

/// A slot's state: whether it was offered to the portal, and what its press runs while on.
struct Bound {
    offered: AtomicBool,
    pressed: Mutex<Option<fn()>>,
}

static QUICK_CONVERT: Bound = Bound::new();
static LAUNCHER: Bound = Bound::new();
static EMOJI: Bound = Bound::new();
static MAGNIFY: Bound = Bound::new();
static COPY_TEXT: Bound = Bound::new();
static SOUND: Bound = Bound::new();

impl Bound {
    const fn new() -> Bound {
        Bound {
            offered: AtomicBool::new(false),
            pressed: Mutex::new(None),
        }
    }
}

impl Slot {
    fn bound(self) -> &'static Bound {
        match self {
            Slot::QuickConvert => &QUICK_CONVERT,
            Slot::Launcher => &LAUNCHER,
            Slot::Emoji => &EMOJI,
            Slot::Magnify => &MAGNIFY,
            Slot::CopyText => &COPY_TEXT,
            Slot::Sound => &SOUND,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Slot::QuickConvert => "quick_convert",
            Slot::Launcher => "launcher",
            Slot::Emoji => "emoji",
            Slot::Magnify => "magnify",
            Slot::CopyText => "copy_text",
            Slot::Sound => "sound",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Slot::QuickConvert => "Quick convert",
            Slot::Launcher => "App launcher",
            Slot::Emoji => "Emoji picker",
            Slot::Magnify => "Magnify",
            Slot::CopyText => "Copy text",
            Slot::Sound => "Sound switcher",
        }
    }
}

/// The portal refuses nothing breve can see: the desktop settles a clash with the user.
pub fn taken(_slot: Slot) -> bool {
    false
}

/// Wayland tells no app which keys are down.
pub fn held(_mods: Mods) -> Option<bool> {
    None
}

pub fn arm(slot: Slot, hotkey: Option<Hotkey>, pressed: fn()) {
    let bound = slot.bound();
    *bound.pressed.lock().unwrap_or_else(|err| err.into_inner()) = hotkey.map(|_| pressed);
    let Some(hotkey) = hotkey else {
        return;
    };
    if bound.offered.swap(true, Ordering::Relaxed) {
        return;
    }
    let shortcut = Shortcut {
        id: slot.id().into(),
        description: slot.description().into(),
        keys: hotkey.portal_trigger(),
    };
    shortcuts::bind(slot.id(), vec![shortcut], move |_| {
        let pressed = *bound.pressed.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(pressed) = pressed {
            pressed();
        }
    });
}

/// The launcher entries' shortcuts, bound together.
static ENTRIES: Mutex<Option<Binding>> = Mutex::new(None);

/// Whether the desktop gives apps shortcuts at all. The launcher asks for its own as breve starts,
/// which finds out.
pub fn offered() -> bool {
    shortcuts::offered()
}

/// Ask for a shortcut for each of the launcher's `entries`, in place of those asked for before,
/// calling `pressed` with an entry's id on each press. None is known to be refused.
pub fn arm_entries(entries: &[Entry], pressed: impl Fn(&str) + Send + 'static) -> Vec<String> {
    let mut bound = ENTRIES.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(bound) = bound.take() {
        bound.close();
    }
    if entries.is_empty() {
        return Vec::new();
    }
    // The desktop keeps the keys it first gave an id, so new keys are a new id.
    let shortcuts = (entries.iter())
        .map(|entry| {
            let keys = entry.hotkey.portal_trigger();
            Shortcut {
                id: format!("{keys} {}", entry.id),
                description: entry.name.clone(),
                keys,
            }
        })
        .collect();
    *bound = Some(shortcuts::bind("entries", shortcuts, move |id| {
        if let Some((_, entry)) = id.split_once(' ') {
            pressed(entry);
        }
    }));
    Vec::new()
}

pub fn heard() -> async_channel::Receiver<Heard> {
    async_channel::bounded(1).1
}

pub fn record(_on: bool) {}
