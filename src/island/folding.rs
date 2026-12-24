//! When the notch looks again at whether to fold. A cursor flicked off the notch doesn't always
//! deliver a "leave", so nothing here waits for one: while the notch is out, a timer that asks the
//! OS where the cursor is stays booked.

use std::time::Duration;

use gpui::Context;

use crate::island::{COLLAPSE_AFTER_LEAVE, PEEK_LINGER};
use crate::{Island, Mode, os};

/// How long after the cursor arrives or leaves to look whether to fold; `None` leaves any look
/// already booked as it is.
fn look_after_hover(mode: Mode, resting: Mode, hovered: bool, hud_shown: bool) -> Option<Duration> {
    if mode == resting {
        return None;
    }
    match mode {
        Mode::Peek => (!hovered && !hud_shown).then_some(PEEK_LINGER),
        Mode::Open | Mode::Hidden => Some(COLLAPSE_AFTER_LEAVE),
    }
}

/// What the notch does once a HUD or a glance no longer decides what it shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Settle {
    Stay,
    /// Being looked at: the plain peek, until the cursor has gone.
    Linger,
    Rest,
}

fn settle(mode: Mode, resting: Mode, looked_at: bool) -> Settle {
    match (mode, resting, looked_at) {
        (Mode::Open, _, _) | (Mode::Hidden, Mode::Hidden | Mode::Open, _) => Settle::Stay,
        (Mode::Peek, Mode::Hidden | Mode::Open, true) => Settle::Linger,
        (Mode::Hidden, Mode::Peek, _) | (Mode::Peek, _, _) => Settle::Rest,
    }
}

impl Island {
    pub(super) fn on_hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.drag_out || self.chip_menu {
            return;
        }
        let hud_shown = self.hud.is_shown();
        if let Some(after) = look_after_hover(self.mode, self.resting(), hovered, hud_shown) {
            self.schedule_collapse(after, cx);
        }
    }

    /// A HUD is over, or the glances changed: show what is left, or fold.
    pub(super) fn settle(&mut self, cx: &mut Context<Self>) {
        let resting = self.resting();
        let looked_at = self.mode == Mode::Peek && self.hwnd.is_some_and(os::cursor_over);
        match settle(self.mode, resting, looked_at) {
            Settle::Stay => {}
            Settle::Linger => {
                self.set_mode(Mode::Peek, cx);
                self.schedule_collapse(PEEK_LINGER, cx);
            }
            Settle::Rest => {
                if self.mode != resting {
                    self.collapse_generation += 1;
                }
                self.set_mode(resting, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_notch_keeps_looking_though_a_leave_may_never_come() {
        for hovered in [true, false] {
            assert_eq!(
                look_after_hover(Mode::Open, Mode::Hidden, hovered, false),
                Some(COLLAPSE_AFTER_LEAVE),
                "hovered: {hovered}"
            );
        }
    }

    #[test]
    fn hovering_books_nothing_at_rest_or_over_a_hud() {
        assert_eq!(look_after_hover(Mode::Peek, Mode::Peek, false, false), None);
        assert_eq!(
            look_after_hover(Mode::Peek, Mode::Hidden, false, true),
            None
        );
        assert_eq!(
            look_after_hover(Mode::Peek, Mode::Hidden, false, false),
            Some(PEEK_LINGER)
        );
    }

    #[test]
    fn a_peek_looked_at_as_its_glance_ends_lingers() {
        assert_eq!(settle(Mode::Peek, Mode::Hidden, true), Settle::Linger);
        assert_eq!(settle(Mode::Peek, Mode::Hidden, false), Settle::Rest);
    }

    #[test]
    fn a_glance_that_came_during_a_hud_shows_after_it() {
        // The HUD came over the open notch, which then folded away.
        assert_eq!(settle(Mode::Hidden, Mode::Peek, false), Settle::Rest);
        assert_eq!(settle(Mode::Hidden, Mode::Hidden, false), Settle::Stay);
        assert_eq!(settle(Mode::Open, Mode::Peek, false), Settle::Stay);
    }
}
