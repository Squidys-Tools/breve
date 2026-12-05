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
}
