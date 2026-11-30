//! Which Escape key events the island takes from the app in front while a tray opened to look is
//! up. A press is taken unless something else is in the middle of using Escape; a release goes
//! wherever its press went. Taking the release of a press that closed a menu would leave Escape
//! held down for the whole system, and the next drag anywhere would cancel itself.

/// Remembers whether the last Escape press was taken, so its release goes the same way.
#[derive(Debug, Default)]
pub struct EscapeTake {
    press_taken: bool,
}

impl EscapeTake {
    pub const fn new() -> Self {
        Self { press_taken: false }
    }

    /// Whether to take this Escape event. `busy`: a drag, a menu or a window of topsy's own wants
    /// Escape, so a press goes to it. A release ignores `busy`: the menu it closed is gone by then.
    pub fn take(&mut self, down: bool, busy: bool) -> bool {
        if down {
            self.press_taken = !busy;
            self.press_taken
        } else {
            std::mem::take(&mut self.press_taken)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_goes_where_its_press_went() {
        let mut escape = EscapeTake::new();
        // Nothing busy: the press folds the tray, and its release is taken with it.
        assert!(escape.take(true, false));
        assert!(escape.take(false, false));
        // A press that closed a menu: the release passes too, though the menu is gone by then.
        assert!(!escape.take(true, true));
        assert!(!escape.take(false, false));
        // A release with no press seen (the hook came in while Escape was held) passes.
        assert!(!escape.take(false, false));
    }

    #[test]
    fn auto_repeat_follows_the_latest_press() {
        let mut escape = EscapeTake::new();
        assert!(escape.take(true, false));
        assert!(escape.take(true, false));
        // A menu came up while the key was held: from here the presses are the menu's.
        assert!(!escape.take(true, true));
        assert!(!escape.take(false, false));
    }
}
