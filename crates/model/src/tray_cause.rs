//! Why the island's tray is open, what it shows for it, and which events fold it away early.
//!
//! Pure model (no OS calls, no clock reads): the island maps hook and drop-target
//! events onto it, so the rules are unit-testable.

use std::time::Duration;

use crate::pager::Page;

/// What the tray was opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCause {
    /// A drag up to the edge: a drag is in progress and the tray is its drop
    /// target. It folds when the drag ends, or sooner if the payload proves undroppable.
    Drag,
    /// A drop landed: open so the file is seen to land.
    Dropped,
    /// A click on the notch or the tray icon: opened to look.
    Opened,
    /// *Show shelf* from the tray icon's menu: opened to look at the shelf.
    Shelf,
    /// *Settings…* from a menu, or a click on the update HUD: opened on the settings.
    Settings,
}

impl TrayCause {
    /// The drop target refused the drag crossing the island, so its payload can
    /// never land. A tray that opened only to catch that drag has nothing to wait
    /// for; any other tray is not about this drag and stays.
    pub fn closed_by_refusal(self) -> bool {
        matches!(self, TrayCause::Drag)
    }

    /// How long the tray waits before folding on its own; a drag's tray waits for the drag.
    pub fn folds_after(self) -> Option<Duration> {
        match self {
            TrayCause::Drag => None,
            TrayCause::Dropped => Some(Duration::from_millis(4000)),
            // Time for the cursor to arrive.
            TrayCause::Opened | TrayCause::Shelf | TrayCause::Settings => {
                Some(Duration::from_millis(5000))
            }
        }
    }

    /// Opened by hand, to look or to change something: Escape folds it. A drag's or a drop's tray
    /// is not the user's to dismiss with a key they may be using elsewhere.
    pub fn escape_folds(self) -> bool {
        match self {
            TrayCause::Opened | TrayCause::Shelf | TrayCause::Settings => true,
            TrayCause::Drag | TrayCause::Dropped => false,
        }
    }

    /// The page the tray opens on. A drag or a drop is about the shelf; opened to look, Home
    /// and its player, as Droppy does.
    pub fn page(self) -> Page {
        match self {
            TrayCause::Opened => Page::Home,
            TrayCause::Drag | TrayCause::Dropped | TrayCause::Shelf => Page::Shelf,
            TrayCause::Settings => Page::Settings,
        }
    }
}

/// The held drag, as far as the tray or the basket is concerned. Once the drop target has refused
/// it, its payload can never land, so nothing reopens them for it until the button comes up: the
/// basket opens under the pointer, and would otherwise flash on every jiggle.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeldDrag {
    refused: bool,
}

impl HeldDrag {
    pub fn refuse(&mut self) {
        self.refused = true;
    }

    pub fn release(&mut self) {
        self.refused = false;
    }

    pub fn may_open_tray(self) -> bool {
        !self.refused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_opened_tray_folds_when_the_drag_is_refused() {
        // The hook can't tell what a drag carries; when the drop target
        // refuses the payload, the tray that opened to catch it has nothing to
        // wait for.
        assert!(TrayCause::Drag.closed_by_refusal());
        assert_eq!(TrayCause::Drag.folds_after(), None);
    }

    #[test]
    fn a_tray_not_opened_for_the_drag_ignores_its_refusal() {
        // It didn't open for the drag: a click-opened shelf shouldn't vanish
        // because a text selection happened to cross it.
        for cause in [
            TrayCause::Opened,
            TrayCause::Shelf,
            TrayCause::Settings,
            TrayCause::Dropped,
        ] {
            assert!(!cause.closed_by_refusal());
            assert!(cause.folds_after().is_some());
        }
    }

    #[test]
    fn a_drag_or_drop_opens_on_the_shelf_and_a_look_on_home() {
        assert_eq!(TrayCause::Drag.page(), Page::Shelf);
        assert_eq!(TrayCause::Dropped.page(), Page::Shelf);
        assert_eq!(TrayCause::Opened.page(), Page::Home);
        assert_eq!(
            TrayCause::Shelf.page(),
            Page::Shelf,
            "Show shelf, from the menu"
        );
        assert_eq!(TrayCause::Settings.page(), Page::Settings);
    }

    #[test]
    fn a_refused_drag_cannot_reopen_the_tray_until_released() {
        let mut drag = HeldDrag::default();
        assert!(drag.may_open_tray());
        drag.refuse();
        assert!(!drag.may_open_tray(), "a further jiggle of the same drag");
        drag.release();
        assert!(drag.may_open_tray(), "the next drag starts fresh");
    }
}
