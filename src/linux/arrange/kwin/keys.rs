//! The keys on KDE. KWin tells of the held key's press ([`script`]) but not of its release, and
//! gives other keys only to the focused surface, so an unseen one takes the keyboard for the length
//! of the hold ([`hold`]). The release shows in the modifiers it is told: Caps Lock is among those
//! held down until it is let go. The rules are `model::arrange::Keys`.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::super::tell;
use super::script::Link;
use crate::log::{LogErr, log};
use crate::os::hold::{self, Owner};
use crate::os::toplevels;
use model::arrange::kwin::Desk;
use model::arrange::{Heard, Key, Keys, Side, Trigger, Verdict};

/// The modifiers' bits in a keymap's mask, the same in every keymap.
const SHIFT: u32 = 1;
const LOCK: u32 = 2;
/// `KEY_CAPSLOCK` in `linux/input-event-codes.h`.
const CAPS_LOCK: u32 = 58;
/// How long KWin's word of breve's own press may take to come.
const ECHO: Duration = Duration::from_millis(100);

static LISTENER: Mutex<Listener> = Mutex::new(Listener {
    on: false,
    link: None,
});
static STATE: Mutex<State> = Mutex::new(State {
    hold: None,
    pressed_back: None,
});

struct Listener {
    on: bool,
    link: Option<Link>,
}

struct State {
    hold: Option<Hold>,
    /// When breve last pressed Caps Lock itself, which KWin tells of like any press.
    pressed_back: Option<Instant>,
}

struct Hold {
    keys: Keys,
    /// The window that had the keyboard.
    uuid: String,
    /// Caps Lock was seen held, so the press that began this toggled it.
    toggled: bool,
}

fn listener() -> MutexGuard<'static, Listener> {
    LISTENER.lock().unwrap_or_else(|err| err.into_inner())
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|err| err.into_inner())
}

/// Listen for the key held, or stop.
pub fn listen(on: bool) {
    let mut listener = listener();
    if std::mem::replace(&mut listener.on, on) == on {
        return;
    }
    if on {
        (std::thread::Builder::new().name("breve-arrange-keys".into()))
            .spawn(run)
            .log_err();
    } else {
        if let Some(link) = listener.link.take() {
            link.close();
        }
        drop(listener);
        let_go();
    }
}

fn run() {
    if !toplevels::wait_for_session().presses() {
        return log(
            "arranging windows needs X11 or KDE (before Plasma 6.8, with breve installed from a package)",
        );
    }
    let told = {
        // Held until the script is in place, so switching off can't miss it.
        let mut listener = listener();
        if !listener.on || listener.link.is_some() {
            return;
        }
        let listening = Link::new().and_then(|link| Ok((link.listen()?, link)));
        let Some((told, link)) = listening.log_err() else {
            return;
        };
        listener.link = Some(link);
        told
    };
    for told in told {
        match Desk::read(&told) {
            Some(desk) => pressed(desk),
            None => log("arranging windows: KWin told something else than expected"),
        }
    }
}

fn pressed(desk: Desk) {
    let mut state = state();
    let ours = (state.pressed_back.take()).is_some_and(|at| at.elapsed() < ECHO);
    if ours || state.hold.is_some() || hold::held_by_switcher() {
        return;
    }
    hold::take(Owner::Arrange);
    let uuid = desk.uuid.clone();
    super::place::remember(desk);
    let mut keys = Keys::new(Trigger::CapsLock);
    let verdict = keys.key(Key::Trigger, true, Instant::now(), || true);
    state.hold = Some(Hold {
        keys,
        uuid,
        toggled: false,
    });
    pass_on(verdict);
}

fn pass_on(verdict: Verdict) {
    if let Some(heard) = verdict.heard {
        tell(heard);
    }
}

/// End the hold, with nothing more to hear.
fn let_go() {
    let over = state().hold.take();
    if let Some(over) = over {
        over.give_back();
    }
}

impl Hold {
    /// Give the keyboard back to the window that had it. KWin would look for one only on the screen
    /// the pointer is on.
    fn give_back(&self) {
        hold::give_back(Owner::Arrange);
        toplevels::activate_uuid(&self.uuid);
    }
}

/// The compositor took the keyboard back (the lock screen, a display gone).
pub(in crate::os) fn lost() {
    if state().hold.take().is_some() {
        tell(Heard::Cancel);
        hold::give_back(Owner::Arrange);
    }
}

/// Sent once as the surface gets the keyboard too: with nothing held any more, a tap is already
/// over.
pub(in crate::os) fn modifiers(depressed: u32) {
    let mut state = state();
    let Some(hold) = &mut state.hold else {
        return;
    };
    let now = Instant::now();
    let shift = depressed & SHIFT != 0;
    hold.keys.key(Key::Shift, shift, now, || false);
    hold.toggled |= depressed & LOCK != 0;
    // Any other modifier is of a shortcut picked in KDE's settings.
    if depressed & !SHIFT != 0 {
        return;
    }
    let verdict = hold.keys.key(Key::Trigger, false, now, || false);
    let over = state.hold.take();
    if !verdict.tap && over.as_ref().is_some_and(|over| over.toggled) {
        // KWin toggled Caps Lock as it was pressed, tap or not.
        state.pressed_back = Some(now);
        press(CAPS_LOCK);
    }
    drop(state);
    if let Some(over) = over {
        over.give_back();
    }
    pass_on(verdict);
}

pub(in crate::os) fn key(code: u32, down: bool) {
    let mut state = state();
    let Some(hold) = &mut state.hold else {
        return;
    };
    let key = key_of(code);
    let verdict = hold.keys.key(key, down, Instant::now(), || false);
    // The rest of the hold is the app's.
    let over = (state.hold).take_if(|_| key == Key::Other && down);
    drop(state);
    pass_on(verdict);
    if let Some(over) = over {
        hand_on(&over, code);
    }
}

/// Give the keyboard back, and the key pressed with it to the app in front.
fn hand_on(over: &Hold, code: u32) {
    let typing = !is_modifier(code);
    // The app is told of no press of a key already down, so it is let go here first.
    if typing {
        press(code);
    }
    over.give_back();
    if typing {
        press(code);
    }
}

fn press(code: u32) {
    if let Some(session) = toplevels::session() {
        session.press(code);
        session.flush();
    }
}

/// Ctrl, Alt and Meta, left and right: an app is told which are down as it gets the keyboard.
fn is_modifier(code: u32) -> bool {
    [29, 56, 97, 100, 125, 126].contains(&code)
}

/// The key with this evdev code (`linux/input-event-codes.h`).
fn key_of(code: u32) -> Key {
    match code {
        1 => Key::Escape,
        14 => Key::Backspace,
        15 => Key::Tab,
        28 | 96 => Key::Enter,
        42 | 54 => Key::Shift,
        57 => Key::Space,
        CAPS_LOCK => Key::Trigger,
        103 => Key::Arrow(Side::Up),
        105 => Key::Arrow(Side::Left),
        106 => Key::Arrow(Side::Right),
        108 => Key::Arrow(Side::Down),
        _ => Key::Other,
    }
}
