//! Escape folding the island, which never has the focus. X11 hands over the one key ([`x11`]).
//! Wayland hands over the whole keyboard or nothing, so breve borrows it ([`hold`]) until Escape,
//! any other key, the pointer leaving the notch, or the notch folding (`model::escape::Borrow`).

mod x11;

pub(super) use x11::note_own;

use std::sync::{Mutex, MutexGuard, OnceLock};

use model::escape::{Borrow, Borrowed};

use super::hold::{self, Owner};
use crate::log::LogErr;

/// `KEY_ESC` in `linux/input-event-codes.h`.
const ESCAPE: u32 = 1;

static PRESSED: OnceLock<async_channel::Sender<()>> = OnceLock::new();
static STATE: Mutex<State> = Mutex::new(State {
    wanted: false,
    borrow: None,
});

struct State {
    /// Between a [`take`] and its end: a keyboard given back meanwhile isn't borrowed again.
    wanted: bool,
    borrow: Option<Borrow>,
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|err| err.into_inner())
}

/// Each Escape taken while [`take`] has it.
pub fn presses() -> async_channel::Receiver<()> {
    let (tx, rx) = async_channel::unbounded();
    PRESSED.set(tx).log_err();
    rx
}

fn pressed() {
    if let Some(pressed) = PRESSED.get() {
        pressed.try_send(()).log_err();
    }
}

/// Take Escape from the app in front, or give it back.
pub fn take(on: bool) {
    if super::x11::on() {
        return x11::take(on);
    }
    let mut state = state();
    if state.wanted == on {
        return;
    }
    state.wanted = on;
    if on && state.borrow.is_none() {
        state.borrow = Some(Borrow::default());
        hold::take(Owner::Escape);
    } else if !on && state.borrow.as_ref().is_some_and(Borrow::can_end) {
        end(&mut state);
    }
}

fn end(state: &mut State) -> bool {
    let borrowed = state.borrow.take().is_some();
    if borrowed {
        hold::give_back(Owner::Escape);
    }
    borrowed
}

/// Give the keyboard back though the notch is still open.
pub(super) fn let_go() {
    end(&mut state());
}

/// Give the keyboard back before a window of breve's own takes it.
pub(super) fn step_aside() {
    if end(&mut state()) {
        hold::settle();
    }
}

pub(super) fn key(code: u32, down: bool) {
    let meant = (state().borrow.as_mut()).and_then(|borrow| borrow.key(code == ESCAPE, down));
    match meant {
        Some(Borrowed::Fold) => pressed(),
        Some(Borrowed::GiveBack) => let_go(),
        None => {}
    }
}
