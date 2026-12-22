//! The switcher's keys. Wayland gives keys only to the focused surface, and the panel must never
//! hold them past the switch while it folds away, so an unseen surface takes the keyboard
//! ([`hold`]) while the switcher is open: Tab, the arrows, Enter and Escape reach it, and so does
//! the release of the key held with Tab. A compositor's own bindings still run meanwhile, so a
//! repeated Alt+Tab comes as another `breve --do switcher`. The rules are `model::switcher::Keys`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

use super::pictures;
use crate::log::{LogErr, log};
use crate::os::hold::{self, Owner};
use crate::os::toplevels;
use model::switcher::{Heard, Key, Keys};

type Channel = (async_channel::Sender<Heard>, async_channel::Receiver<Heard>);

static HEARD: OnceLock<Channel> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(false);
static KEYS: Mutex<Keys> = Mutex::new(Keys::new());

/// The modifiers' bits in a keymap's mask, the same in every keymap.
const SHIFT: u32 = 1;
const HELD: u32 = 1 << 2 | 1 << 3 | 1 << 6;

fn channel() -> &'static Channel {
    HEARD.get_or_init(async_channel::unbounded)
}

fn keys() -> MutexGuard<'static, Keys> {
    KEYS.lock().unwrap_or_else(|err| err.into_inner())
}

/// What each key taken meant.
pub fn heard() -> async_channel::Receiver<Heard> {
    channel().1.clone()
}

/// Answer `breve --do switcher`, or stop.
pub fn listen(on: bool) {
    ON.store(on, Ordering::Relaxed);
    if !on {
        closed();
        pictures::forget();
    }
}

/// Open the switcher, or step it if it is open.
pub fn asked(back: bool) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    if !toplevels::lists_windows() {
        return log("no window switcher: the compositor doesn't list windows");
    }
    let heard = keys().asked(back);
    if let Heard::Open { .. } = heard {
        hold::take(Owner::Switcher);
    }
    channel().0.try_send(heard).log_err();
}

/// The switcher closed: let go of the keyboard.
pub fn closed() {
    keys().closed();
    pictures::stop();
    hold::give_back(Owner::Switcher);
}

fn pressed(key: Key, down: bool) {
    let verdict = keys().key(key, down);
    if let Some(heard) = verdict.heard {
        channel().0.try_send(heard).log_err();
    }
}

/// The compositor took the keyboard back (the lock screen, a display gone): with no way to hear
/// the keys, the switcher closes.
pub(in crate::os) fn lost() {
    pressed(Key::Escape, true);
}

pub(in crate::os) fn key(code: u32, down: bool) {
    pressed(key_of(code), down);
}

/// Sent once as the surface gets the keyboard too: with nothing held any more, a quick Alt+Tab has
/// already been let go, and switches.
pub(in crate::os) fn modifiers(depressed: u32) {
    pressed(Key::Shift, depressed & SHIFT != 0);
    pressed(Key::Alt, depressed & HELD != 0);
}

/// The key with this evdev code (`linux/input-event-codes.h`).
fn key_of(code: u32) -> Key {
    match code {
        1 => Key::Escape,
        15 => Key::Tab,
        28 | 96 => Key::Enter,
        103 => Key::Up,
        105 => Key::Left,
        106 => Key::Right,
        108 => Key::Down,
        _ => Key::Other,
    }
}
