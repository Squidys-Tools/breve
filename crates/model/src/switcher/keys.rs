//! Which keys the switcher takes from the app in front, and what they mean.

use super::Move;

/// A key the switcher listens for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Alt,
    Shift,
    Tab,
    Escape,
    Enter,
    Left,
    Right,
    Up,
    Down,
    Other,
}

impl Key {
    /// The keys whose press can be taken, as a bit each; the rest are never taken.
    fn bit(self) -> u8 {
        match self {
            Key::Tab => 1,
            Key::Escape => 2,
            Key::Enter => 4,
            Key::Left => 8,
            Key::Right => 16,
            Key::Up => 32,
            Key::Down => 64,
            Key::Alt | Key::Shift | Key::Other => 0,
        }
    }
}

/// What a key meant to the switcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Alt+Tab: open, on the window just left, or with Shift on the least recent.
    Open {
        back: bool,
    },
    Go(Move),
    /// Switch to the chosen window: Alt let go, or Enter.
    Commit,
    /// Escape: close without switching.
    Cancel,
}

/// A key event's verdict: what it meant, and whether the app in front must not see it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    pub heard: Option<Heard>,
    pub take: bool,
}

/// Reads the keys on their way to the app in front. Tab is taken only while Alt is held, and
/// the other keys only while the switcher is open. A release is taken only if its press was:
/// taking the release of a press that went elsewhere would leave the key held down for the
/// whole system. Alt itself always passes, so the system never sees it stuck.
#[derive(Clone, Debug, Default)]
pub struct Keys {
    alt: bool,
    shift: bool,
    open: bool,
    /// Keys whose press was taken and whose release is still to come.
    taken: u8,
}

impl Keys {
    pub const fn new() -> Self {
        Self {
            alt: false,
            shift: false,
            open: false,
            taken: 0,
        }
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The switcher closed on its own (a click on a card, or a window of its going away).
    pub fn closed(&mut self) {
        self.open = false;
    }

    /// Asked for by a command rather than its keys: opens it, or steps once it is open.
    pub fn asked(&mut self, back: bool) -> Heard {
        if self.open {
            return Heard::Go(if back { Move::Back } else { Move::Next });
        }
        self.open = true;
        Heard::Open { back }
    }

    pub fn key(&mut self, key: Key, down: bool) -> Verdict {
        match key {
            Key::Alt => {
                self.alt = down;
                let heard = (!down && self.open).then(|| {
                    self.open = false;
                    Heard::Commit
                });
                return Verdict { heard, take: false };
            }
            Key::Shift => {
                self.shift = down;
                return Verdict::default();
            }
            Key::Other => return Verdict::default(),
            Key::Tab | Key::Escape | Key::Enter | Key::Left | Key::Right | Key::Up | Key::Down => {}
        }
        if !down {
            let take = self.taken & key.bit() != 0;
            self.taken &= !key.bit();
            return Verdict { heard: None, take };
        }
        let heard = match key {
            Key::Tab if self.alt && self.open => {
                Some(Heard::Go(if self.shift { Move::Back } else { Move::Next }))
            }
            Key::Tab if self.alt => {
                self.open = true;
                Some(Heard::Open { back: self.shift })
            }
            _ if !self.open => None,
            Key::Escape => {
                self.open = false;
                Some(Heard::Cancel)
            }
            Key::Enter => {
                self.open = false;
                Some(Heard::Commit)
            }
            Key::Left => Some(Heard::Go(Move::Left)),
            Key::Right => Some(Heard::Go(Move::Right)),
            Key::Up => Some(Heard::Go(Move::Up)),
            Key::Down => Some(Heard::Go(Move::Down)),
            Key::Tab | Key::Alt | Key::Shift | Key::Other => None,
        };
        // A held key repeats its press: it goes where the first one went.
        let take = heard.is_some() || self.taken & key.bit() != 0;
        if take {
            self.taken |= key.bit();
        }
        Verdict { heard, take }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(keys: &mut Keys, key: Key) -> Verdict {
        keys.key(key, true)
    }

    fn release(keys: &mut Keys, key: Key) -> Verdict {
        keys.key(key, false)
    }

    #[test]
    fn alt_tab_opens_tab_steps_and_letting_go_switches() {
        let mut keys = Keys::new();
        assert_eq!(press(&mut keys, Key::Alt), Verdict::default());
        let opened = press(&mut keys, Key::Tab);
        assert_eq!(opened.heard, Some(Heard::Open { back: false }));
        assert!(opened.take);
        assert!(release(&mut keys, Key::Tab).take);
        assert_eq!(
            press(&mut keys, Key::Tab).heard,
            Some(Heard::Go(Move::Next))
        );
        assert!(release(&mut keys, Key::Tab).take);
        press(&mut keys, Key::Shift);
        assert_eq!(
            press(&mut keys, Key::Tab).heard,
            Some(Heard::Go(Move::Back))
        );
        release(&mut keys, Key::Tab);
        release(&mut keys, Key::Shift);
        let let_go = release(&mut keys, Key::Alt);
        // Alt's release reaches the system, or it would stay held.
        assert_eq!(let_go.heard, Some(Heard::Commit));
        assert!(!let_go.take);
        assert!(!keys.is_open());
    }

    #[test]
    fn a_command_opens_then_steps_and_no_key_held_switches() {
        let mut keys = Keys::new();
        assert_eq!(keys.asked(false), Heard::Open { back: false });
        press(&mut keys, Key::Alt);
        assert_eq!(keys.asked(false), Heard::Go(Move::Next));
        assert_eq!(keys.asked(true), Heard::Go(Move::Back));
        assert_eq!(release(&mut keys, Key::Alt).heard, Some(Heard::Commit));
        // Alt already up by the time the keys can be read.
        assert_eq!(keys.asked(true), Heard::Open { back: true });
        assert_eq!(release(&mut keys, Key::Alt).heard, Some(Heard::Commit));
        assert_eq!(release(&mut keys, Key::Alt).heard, None);
    }

    #[test]
    fn shift_alt_tab_opens_backwards() {
        let mut keys = Keys::new();
        press(&mut keys, Key::Shift);
        press(&mut keys, Key::Alt);
        assert_eq!(
            press(&mut keys, Key::Tab).heard,
            Some(Heard::Open { back: true })
        );
    }

    #[test]
    fn tab_without_alt_and_keys_while_closed_pass() {
        let mut keys = Keys::new();
        assert_eq!(press(&mut keys, Key::Tab), Verdict::default());
        assert_eq!(release(&mut keys, Key::Tab), Verdict::default());
        for key in [Key::Escape, Key::Enter, Key::Left, Key::Down] {
            assert_eq!(press(&mut keys, key), Verdict::default());
            assert_eq!(release(&mut keys, key), Verdict::default());
        }
    }

    #[test]
    fn escape_cancels_and_its_release_goes_with_it() {
        let mut keys = Keys::new();
        press(&mut keys, Key::Alt);
        press(&mut keys, Key::Tab);
        release(&mut keys, Key::Tab);
        let escape = press(&mut keys, Key::Escape);
        assert_eq!(escape.heard, Some(Heard::Cancel));
        assert!(escape.take);
        assert!(release(&mut keys, Key::Escape).take);
        // Closed: letting go of Alt switches to nothing.
        assert_eq!(release(&mut keys, Key::Alt).heard, None);
    }

    #[test]
    fn arrows_and_enter_while_open() {
        let mut keys = Keys::new();
        press(&mut keys, Key::Alt);
        press(&mut keys, Key::Tab);
        assert_eq!(
            press(&mut keys, Key::Down).heard,
            Some(Heard::Go(Move::Down))
        );
        // Held, it repeats its press.
        assert_eq!(
            press(&mut keys, Key::Down).heard,
            Some(Heard::Go(Move::Down))
        );
        assert!(release(&mut keys, Key::Down).take);
        let enter = press(&mut keys, Key::Enter);
        assert_eq!(enter.heard, Some(Heard::Commit));
        // Its release is taken although the switcher has closed.
        assert!(release(&mut keys, Key::Enter).take);
        assert_eq!(release(&mut keys, Key::Alt).heard, None);
    }

    #[test]
    fn a_release_whose_press_went_elsewhere_passes() {
        let mut keys = Keys::new();
        // The hook came in while Tab was held.
        assert!(!release(&mut keys, Key::Tab).take);
        // Escape pressed before the switcher opened, let go while it is open.
        press(&mut keys, Key::Escape);
        press(&mut keys, Key::Alt);
        press(&mut keys, Key::Tab);
        assert!(!release(&mut keys, Key::Escape).take);
    }

    #[test]
    fn closing_by_a_click_forgets_the_open_switcher() {
        let mut keys = Keys::new();
        press(&mut keys, Key::Alt);
        press(&mut keys, Key::Tab);
        keys.closed();
        assert_eq!(release(&mut keys, Key::Alt).heard, None);
        // Alt is still held: Tab opens it again.
        press(&mut keys, Key::Alt);
        assert_eq!(
            press(&mut keys, Key::Tab).heard,
            Some(Heard::Open { back: false })
        );
    }
}
