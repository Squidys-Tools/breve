//! Which keys arranging takes from the app in front while its own key is held, and what they mean.

use std::time::{Duration, Instant};

use super::Slot;

/// How long the key is held before the ring opens. Let go sooner, with nothing picked, it was a
/// plain press of that key.
pub const HOLD: Duration = Duration::from_millis(180);

/// The key held to arrange.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trigger {
    #[default]
    CapsLock,
    RightCtrl,
}

impl Trigger {
    /// Whether apps never see it pressed until it turns out to be a tap: Caps Lock would toggle.
    /// A Ctrl does nothing by itself, and other keys still need to see it.
    fn is_kept(self) -> bool {
        match self {
            Trigger::CapsLock => true,
            Trigger::RightCtrl => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Up,
    Right,
    Down,
}

/// A key as arranging sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Trigger,
    Shift,
    Arrow(Side),
    Space,
    Enter,
    Backspace,
    Tab,
    Escape,
    Other,
}

impl Key {
    /// The keys whose press can be taken, as a bit each.
    fn bit(self) -> u16 {
        match self {
            Key::Arrow(Side::Left) => 1,
            Key::Arrow(Side::Up) => 2,
            Key::Arrow(Side::Right) => 4,
            Key::Arrow(Side::Down) => 8,
            Key::Space => 16,
            Key::Enter => 32,
            Key::Backspace => 64,
            Key::Tab => 128,
            Key::Escape => 256,
            Key::Trigger | Key::Shift | Key::Other => 0,
        }
    }
}

/// What a key meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// The key went down: the ring opens after [`HOLD`], or at the first pick.
    Held,
    Pick(Slot),
    /// Put the window back where it was before it was arranged.
    Restore,
    /// To the next screen, or the one before.
    Screen {
        back: bool,
    },
    /// The key was let go: put the window where it was picked to go.
    Commit,
    /// Leave the window alone, and wait for the key to be let go.
    Cancel,
}

/// A key event's verdict: what it meant, whether the app in front must not see it, and whether
/// the held key turned out to be plain typing, so its press is to be made up for before this one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    pub heard: Option<Heard>,
    pub take: bool,
    pub tap: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    /// Held, and `used` once a key has picked something.
    Held { since: Instant, used: bool },
    /// Cancelled, or typed over: nothing more until the key is let go.
    Spent,
}

/// Reads the keys on their way to the app in front. As in the window switcher, a release is taken
/// only if its press was, so no app is left with a key held down.
#[derive(Clone, Debug, Default)]
pub struct Keys {
    trigger: Trigger,
    phase: Phase,
    shift: bool,
    /// Keys whose press was taken and whose release is still to come.
    taken: u16,
    /// The arrow pressed last, while it is down: another beside it makes a corner.
    arrow: Option<Side>,
}

impl Keys {
    pub fn new(trigger: Trigger) -> Self {
        Self {
            trigger,
            ..Self::default()
        }
    }

    /// `free`: there is a window to arrange, asked only as the held key goes down.
    pub fn key(
        &mut self,
        key: Key,
        down: bool,
        now: Instant,
        free: impl FnOnce() -> bool,
    ) -> Verdict {
        match (key, down) {
            (Key::Trigger, true) => self.pressed(now, free),
            (Key::Trigger, false) => self.let_go(now),
            (Key::Shift, _) => {
                self.shift = down;
                Verdict::default()
            }
            (Key::Other, true) => self.typed(now),
            (Key::Other, false) => Verdict::default(),
            (_, true) => self.picked(key),
            (_, false) => {
                if let Key::Arrow(side) = key {
                    self.arrow = self.arrow.filter(|held| *held != side);
                }
                let take = self.taken & key.bit() != 0;
                self.taken &= !key.bit();
                Verdict {
                    take,
                    ..Verdict::default()
                }
            }
        }
    }

    fn pressed(&mut self, now: Instant, free: impl FnOnce() -> bool) -> Verdict {
        let first = self.phase == Phase::Idle;
        if first && !free() {
            // The key is the app's until it is pressed again.
            return Verdict::default();
        }
        if first {
            self.phase = Phase::Held {
                since: now,
                used: false,
            };
        }
        Verdict {
            heard: first.then_some(Heard::Held),
            take: self.trigger.is_kept(),
            tap: false,
        }
    }

    fn let_go(&mut self, now: Instant) -> Verdict {
        let phase = std::mem::take(&mut self.phase);
        self.arrow = None;
        let kept = self.trigger.is_kept();
        match phase {
            Phase::Idle => Verdict::default(),
            Phase::Held { since, used } => Verdict {
                heard: Some(Heard::Commit),
                take: kept,
                tap: kept && !used && now.duration_since(since) < HOLD,
            },
            Phase::Spent => Verdict {
                take: kept,
                ..Verdict::default()
            },
        }
    }

    /// A key that means nothing here: the user is typing, or pressing a shortcut of the app's.
    fn typed(&mut self, now: Instant) -> Verdict {
        let Phase::Held { since, used } = self.phase else {
            return Verdict::default();
        };
        self.phase = Phase::Spent;
        let tap = self.trigger.is_kept() && !used && now.duration_since(since) < HOLD;
        Verdict {
            heard: Some(Heard::Cancel),
            // Pressed again after the tap, so the app sees them in the order they were typed.
            take: tap,
            tap,
        }
    }

    fn picked(&mut self, key: Key) -> Verdict {
        let bit = key.bit();
        // A held key repeats its press: it steps nothing, and goes where the first one went.
        let repeats = self.taken & bit != 0;
        let Phase::Held { since, .. } = self.phase else {
            return Verdict {
                take: repeats,
                ..Verdict::default()
            };
        };
        if repeats {
            return Verdict {
                take: true,
                ..Verdict::default()
            };
        }
        self.phase = Phase::Held { since, used: true };
        self.taken |= bit;
        let heard = match key {
            Key::Arrow(side) => {
                let slot = corner(self.arrow, side);
                self.arrow = Some(side);
                Some(Heard::Pick(slot))
            }
            Key::Space => Some(Heard::Pick(Slot::Fill)),
            Key::Enter => Some(Heard::Pick(Slot::Centre)),
            Key::Backspace => Some(Heard::Restore),
            Key::Tab => Some(Heard::Screen { back: self.shift }),
            Key::Escape => {
                self.phase = Phase::Spent;
                Some(Heard::Cancel)
            }
            Key::Trigger | Key::Shift | Key::Other => None,
        };
        Verdict {
            heard,
            take: true,
            tap: false,
        }
    }
}

/// Where `side` points with `held` down too: a corner for two arrows at right angles.
fn corner(held: Option<Side>, side: Side) -> Slot {
    let alone = match side {
        Side::Left => Slot::Left,
        Side::Up => Slot::Top,
        Side::Right => Slot::Right,
        Side::Down => Slot::Bottom,
    };
    match (held, side) {
        (Some(Side::Left), Side::Up) | (Some(Side::Up), Side::Left) => Slot::TopLeft,
        (Some(Side::Right), Side::Up) | (Some(Side::Up), Side::Right) => Slot::TopRight,
        (Some(Side::Left), Side::Down) | (Some(Side::Down), Side::Left) => Slot::BottomLeft,
        (Some(Side::Right), Side::Down) | (Some(Side::Down), Side::Right) => Slot::BottomRight,
        (None | Some(Side::Left | Side::Right | Side::Up | Side::Down), _) => alone,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keys at a time of the test's choosing, milliseconds in.
    struct Board {
        keys: Keys,
        start: Instant,
    }

    impl Board {
        fn new(trigger: Trigger) -> Self {
            Self {
                keys: Keys::new(trigger),
                start: Instant::now(),
            }
        }

        fn at(&mut self, ms: u64, key: Key, down: bool) -> Verdict {
            let now = self.start + Duration::from_millis(ms);
            self.keys.key(key, down, now, || true)
        }
    }

    const LEFT: Key = Key::Arrow(Side::Left);
    const UP: Key = Key::Arrow(Side::Up);

    #[test]
    fn a_tap_of_caps_lock_still_reaches_the_app() {
        let mut board = Board::new(Trigger::CapsLock);
        let down = board.at(0, Key::Trigger, true);
        assert_eq!(down.heard, Some(Heard::Held));
        assert!(down.take && !down.tap);
        let up = board.at(90, Key::Trigger, false);
        assert!(up.take && up.tap);
    }

    #[test]
    fn a_held_caps_lock_never_toggles() {
        let mut board = Board::new(Trigger::CapsLock);
        board.at(0, Key::Trigger, true);
        let repeat = board.at(500, Key::Trigger, true);
        assert_eq!(repeat.heard, None);
        assert!(repeat.take);
        let up = board.at(900, Key::Trigger, false);
        assert_eq!(up.heard, Some(Heard::Commit));
        assert!(up.take && !up.tap);
    }

    #[test]
    fn a_quick_chord_arranges_and_is_no_tap() {
        let mut board = Board::new(Trigger::CapsLock);
        board.at(0, Key::Trigger, true);
        let left = board.at(40, LEFT, true);
        assert_eq!(left.heard, Some(Heard::Pick(Slot::Left)));
        assert!(left.take);
        let up = board.at(80, Key::Trigger, false);
        assert_eq!(up.heard, Some(Heard::Commit));
        assert!(!up.tap);
        // Its press was taken, so its release is too, though the trigger is gone.
        assert!(board.at(100, LEFT, false).take);
        assert!(
            !board.at(120, LEFT, true).take,
            "the arrow is the app's again"
        );
    }

    #[test]
    fn pressing_again_steps_but_holding_does_not() {
        let mut board = Board::new(Trigger::CapsLock);
        board.at(0, Key::Trigger, true);
        board.at(200, LEFT, true);
        let repeat = board.at(700, LEFT, true);
        assert_eq!(repeat.heard, None);
        assert!(repeat.take);
        board.at(800, LEFT, false);
        let again = board.at(900, LEFT, true);
        assert_eq!(again.heard, Some(Heard::Pick(Slot::Left)));
    }

    #[test]
    fn two_arrows_make_a_corner_and_one_let_go_makes_a_side() {
        let mut board = Board::new(Trigger::CapsLock);
        board.at(0, Key::Trigger, true);
        board.at(200, LEFT, true);
        assert_eq!(
            board.at(240, UP, true).heard,
            Some(Heard::Pick(Slot::TopLeft))
        );
        board.at(300, LEFT, false);
        board.at(310, UP, false);
        assert_eq!(board.at(400, UP, true).heard, Some(Heard::Pick(Slot::Top)));
    }

    #[test]
    fn opposite_arrows_take_the_newer() {
        let mut board = Board::new(Trigger::CapsLock);
        board.at(0, Key::Trigger, true);
        board.at(200, LEFT, true);
        let right = board.at(240, Key::Arrow(Side::Right), true);
        assert_eq!(right.heard, Some(Heard::Pick(Slot::Right)));
    }

    #[test]
    fn typing_straight_after_caps_lock_keeps_both_keys_in_order() {
        let mut board = Board::new(Trigger::CapsLock);
        board.at(0, Key::Trigger, true);
        let letter = board.at(60, Key::Other, true);
        assert_eq!(letter.heard, Some(Heard::Cancel));
        assert!(letter.take && letter.tap);
        assert!(!board.at(90, Key::Other, false).take);
        let up = board.at(120, Key::Trigger, false);
        assert_eq!(up.heard, None);
        assert!(up.take && !up.tap, "the tap was already made up for");
    }

    #[test]
    fn a_letter_with_the_ring_up_puts_it_away() {
        let mut board = Board::new(Trigger::CapsLock);
        board.at(0, Key::Trigger, true);
        let letter = board.at(400, Key::Other, true);
        assert_eq!(letter.heard, Some(Heard::Cancel));
        assert!(!letter.take && !letter.tap);
        assert!(!board.at(450, LEFT, true).take);
    }

    #[test]
    fn escape_leaves_the_window_until_the_key_is_pressed_again() {
        let mut board = Board::new(Trigger::CapsLock);
        board.at(0, Key::Trigger, true);
        board.at(200, LEFT, true);
        let escape = board.at(300, Key::Escape, true);
        assert_eq!(escape.heard, Some(Heard::Cancel));
        assert!(escape.take);
        assert!(board.at(310, Key::Escape, false).take);
        assert_eq!(board.at(400, Key::Trigger, false).heard, None);
        assert_eq!(board.at(500, Key::Trigger, true).heard, Some(Heard::Held));
    }

    #[test]
    fn right_ctrl_stays_the_apps_and_its_shortcuts_still_work() {
        let mut board = Board::new(Trigger::RightCtrl);
        assert!(!board.at(0, Key::Trigger, true).take);
        let copy = board.at(50, Key::Other, true);
        assert_eq!(copy.heard, Some(Heard::Cancel));
        assert!(!copy.take && !copy.tap);
        let up = board.at(90, Key::Trigger, false);
        assert_eq!(up, Verdict::default());
    }

    #[test]
    fn tab_moves_between_screens_and_shift_goes_back() {
        let mut board = Board::new(Trigger::CapsLock);
        board.at(0, Key::Trigger, true);
        let next = board.at(200, Key::Tab, true);
        assert_eq!(next.heard, Some(Heard::Screen { back: false }));
        board.at(220, Key::Tab, false);
        assert!(!board.at(230, Key::Shift, true).take);
        let back = board.at(240, Key::Tab, true);
        assert_eq!(back.heard, Some(Heard::Screen { back: true }));
    }

    #[test]
    fn with_no_window_to_arrange_every_key_is_the_apps() {
        let mut keys = Keys::new(Trigger::CapsLock);
        let now = Instant::now();
        let down = keys.key(Key::Trigger, true, now, || false);
        assert_eq!(down, Verdict::default());
        assert_eq!(keys.key(LEFT, true, now, || true), Verdict::default());
        let up = keys.key(Key::Trigger, false, now, || true);
        assert_eq!(up, Verdict::default());
    }
}
