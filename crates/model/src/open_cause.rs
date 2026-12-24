//! Why the island is open, what it shows for it, and which events fold it away early.
//!
//! Pure model (no OS calls, no clock reads): the island maps hook and drop-target
//! events onto it, so the rules are unit-testable.

use std::time::Duration;

use crate::pager::Page;

/// What the open notch was opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenCause {
    /// A drag up to the edge: a drag is in progress and the open notch is its drop
    /// target. It folds when the drag ends, or sooner if the payload proves undroppable.
    Drag,
    /// A drop landed: open so the file is seen to land.
    Dropped,
    /// A click on the notch or the tray icon: opened to look.
    Opened,
    /// The cursor rested on the top edge (*Open on hover*): opened to look, without a click.
    Hovered,
    /// *Show ledge* from the tray icon's menu: opened to look at the ledge.
    Ledge,
    /// *Settings…* from a menu, or a click on the update HUD: opened on the settings.
    Settings,
    /// A kit's line in the tray icon's menu that shows on the Kits page (Camera).
    Kits,
}

impl OpenCause {
    /// The drop target refused the drag crossing the island, so its payload can
    /// never land. A notch that opened only to catch that drag has nothing to wait
    /// for; any other open notch is not about this drag and stays.
    pub fn closed_by_refusal(self) -> bool {
        matches!(self, OpenCause::Drag)
    }

    /// How long the open notch waits before folding on its own; a drag's open notch waits for the drag.
    pub fn folds_after(self) -> Option<Duration> {
        match self {
            OpenCause::Drag => None,
            OpenCause::Dropped => Some(Duration::from_millis(4000)),
            // Brought down by the cursor resting on the edge, so it is under the cursor already; it
            // folds as soon as the cursor has gone, as the peek did, so brushing the top costs little.
            OpenCause::Hovered => Some(Duration::from_millis(400)),
            // Time for the cursor to arrive.
            OpenCause::Opened | OpenCause::Ledge | OpenCause::Settings | OpenCause::Kits => {
                Some(Duration::from_millis(5000))
            }
        }
    }

    /// Opened by hand, to look or to change something: Escape folds it. A drag's or a drop's open notch,
    /// or one the cursor brought down in passing, is not the user's to dismiss with a key they may be
    /// using elsewhere.
    pub fn escape_folds(self) -> bool {
        match self {
            OpenCause::Opened | OpenCause::Ledge | OpenCause::Settings | OpenCause::Kits => true,
            OpenCause::Drag | OpenCause::Dropped | OpenCause::Hovered => false,
        }
    }

    /// The page the notch opens on. A drag or a drop is about the ledge; opened to look, Home
    /// and its player, as Droppy does.
    pub fn page(self) -> Page {
        match self {
            OpenCause::Opened | OpenCause::Hovered => Page::Home,
            OpenCause::Drag | OpenCause::Dropped | OpenCause::Ledge => Page::Ledge,
            OpenCause::Settings => Page::Settings,
            OpenCause::Kits => Page::Kits,
        }
    }
}

/// The drag the drop target last refused, by the button press that held it. Its payload can never land, so
/// nothing reopens the open notch or the stash for that press: the stash opens under the pointer, and
/// would otherwise flash on every jiggle. A refusal can be heard after the button is up, so it names
/// its press rather than waiting for a release to clear it.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeldDrag {
    refused: Option<u32>,
}

impl HeldDrag {
    pub fn refuse(&mut self, press: u32) {
        self.refused = Some(press);
    }

    pub fn may_open_tray(self, press: u32) -> bool {
        self.refused != Some(press)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_opened_tray_folds_when_the_drag_is_refused() {
        // The hook can't tell what a drag carries; when the drop target
        // refuses the payload, the open notch that opened to catch it has nothing to
        // wait for.
        assert!(OpenCause::Drag.closed_by_refusal());
        assert_eq!(OpenCause::Drag.folds_after(), None);
    }

    #[test]
    fn a_tray_not_opened_for_the_drag_ignores_its_refusal() {
        // It didn't open for the drag: a click-opened ledge shouldn't vanish
        // because a text selection happened to cross it.
        for cause in [
            OpenCause::Opened,
            OpenCause::Hovered,
            OpenCause::Ledge,
            OpenCause::Settings,
            OpenCause::Kits,
            OpenCause::Dropped,
        ] {
            assert!(!cause.closed_by_refusal());
            assert!(cause.folds_after().is_some());
        }
    }

    #[test]
    fn a_drag_or_drop_opens_on_the_ledge_and_a_look_on_home() {
        assert_eq!(OpenCause::Drag.page(), Page::Ledge);
        assert_eq!(OpenCause::Dropped.page(), Page::Ledge);
        assert_eq!(OpenCause::Opened.page(), Page::Home);
        assert_eq!(
            OpenCause::Ledge.page(),
            Page::Ledge,
            "Show ledge, from the menu"
        );
        assert_eq!(OpenCause::Settings.page(), Page::Settings);
        assert_eq!(OpenCause::Kits.page(), Page::Kits, "Camera, from the menu");
    }

    #[test]
    fn a_hover_opens_on_home_and_folds_soon_without_taking_escape() {
        assert_eq!(OpenCause::Hovered.page(), Page::Home);
        assert!(!OpenCause::Hovered.escape_folds(), "Escape stays the app's");
        let hovered = OpenCause::Hovered.folds_after().unwrap();
        assert!(hovered < OpenCause::Opened.folds_after().unwrap());
    }

    #[test]
    fn a_refused_drag_cannot_reopen_the_tray_but_the_next_one_can() {
        let mut drag = HeldDrag::default();
        assert!(drag.may_open_tray(1));
        drag.refuse(1);
        assert!(!drag.may_open_tray(1), "a further jiggle of the same drag");
        assert!(drag.may_open_tray(2), "however late the refusal was heard");
    }
}
