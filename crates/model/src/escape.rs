//! Which Escape key events the island takes from the app in front while a notch opened to look is
//! up. A press is taken unless something else is in the middle of using Escape; its auto-repeats
//! and its release go wherever it went. Taking the release of a press that closed a menu would leave Escape
//! held down for the whole system, and the next drag anywhere would cancel itself.

/// While Escape is held, whether its press was taken, so its repeats and release go the same way.
#[derive(Debug, Default)]
pub struct EscapeTake {
    held: Option<bool>,
}

impl EscapeTake {
    pub const fn new() -> Self {
        Self { held: None }
    }

    /// Whether to take this Escape event. `busy`: a drag, a menu or a window of breve's own wants
    /// Escape, so a new press goes to it. Repeats and the release ignore `busy`: the menu the
    /// press closed is gone by then.
    pub fn take(&mut self, down: bool, busy: bool) -> bool {
        if down {
            *self.held.get_or_insert(!busy)
        } else {
            self.held.take().unwrap_or(false)
        }
    }
}

/// What a key means while breve holds the whole keyboard only to hear Escape (Linux, on Wayland).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Borrowed {
    /// Fold the notch.
    Fold,
    /// Let the keyboard go.
    GiveBack,
}

/// The keyboard, borrowed for as long as the notch is open. Any other key gives it back, a
/// modifier too, so of a shortcut only the modifier's press is missed. An Escape that was taken is
/// heard to its release, or the app in front would find it held down.
#[derive(Debug, Default)]
pub struct Borrow {
    escape_down: bool,
}

impl Borrow {
    pub fn key(&mut self, escape: bool, down: bool) -> Option<Borrowed> {
        match (escape, down) {
            (true, true) if self.escape_down => None,
            (true, true) => {
                self.escape_down = true;
                Some(Borrowed::Fold)
            }
            (true, false) => std::mem::take(&mut self.escape_down).then_some(Borrowed::GiveBack),
            (false, true) if !self.escape_down => Some(Borrowed::GiveBack),
            // A key held since before (the shortcut that opened the notch), let go.
            (false, true | false) => None,
        }
    }

    /// Whether the keyboard can go back now that the notch has folded.
    pub fn can_end(&self) -> bool {
        !self.escape_down
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_goes_where_its_press_went() {
        let mut escape = EscapeTake::new();
        // Nothing busy: the press folds the notch, and its release is taken with it.
        assert!(escape.take(true, false));
        assert!(escape.take(false, false));
        // A press that closed a menu: the release passes too, though the menu is gone by then.
        assert!(!escape.take(true, true));
        assert!(!escape.take(false, false));
        // A release with no press seen (the hook came in while Escape was held) passes.
        assert!(!escape.take(false, false));
    }

    #[test]
    fn auto_repeat_follows_its_press() {
        let mut escape = EscapeTake::new();
        // Held to close a menu: the repeats after the menu is gone, and the release, pass too.
        assert!(!escape.take(true, true));
        assert!(!escape.take(true, false));
        assert!(!escape.take(false, false));
        // Held to fold the notch: the repeats are taken with the press.
        assert!(escape.take(true, false));
        assert!(escape.take(true, true));
        assert!(escape.take(false, false));
    }

    #[test]
    fn a_borrowed_escape_folds_once_and_is_heard_to_its_release() {
        let mut borrow = Borrow::default();
        assert_eq!(borrow.key(true, true), Some(Borrowed::Fold));
        assert!(!borrow.can_end());
        assert_eq!(borrow.key(true, true), None);
        assert_eq!(borrow.key(false, true), None);
        assert_eq!(borrow.key(true, false), Some(Borrowed::GiveBack));
        assert!(borrow.can_end());
    }

    #[test]
    fn any_other_press_gives_the_keyboard_back() {
        let mut borrow = Borrow::default();
        // The keys of the shortcut that opened the notch come up first, Escape's among them.
        assert_eq!(borrow.key(false, false), None);
        assert_eq!(borrow.key(true, false), None);
        assert_eq!(borrow.key(false, true), Some(Borrowed::GiveBack));
        assert!(borrow.can_end());
    }
}
