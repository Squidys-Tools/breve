//! Placing a floating frame: the stash, the floating player and the tray icon's menu.

use gpui::App;

use gpui_glass::{Bar, DesktopGlass, Petals};

use super::{
    FLOATING_LENS_FLOOR, Frame, MENU_FLOOR, MENU_LENS_FLOOR, MENU_RADIUS, PALETTE_BLACK_UNTIL,
    PALETTE_LENS_FLOOR, PANEL_FLOOR, PANEL_LENS_FLOOR, Place, STASH_FLOOR,
};
use crate::os;

/// Room round a hanging body in what its lens reads, logical pixels.
const AROUND: f32 = 80.0;

impl Frame {
    /// The same glass, floating: the stash's window, placed with [`Frame::float_at`].
    pub fn floating(mut self) -> Self {
        self.anchor = None;
        self.place = Place::Floating {
            center: (0, 0),
            scale: self.scale,
        };
        self.floor = STASH_FLOOR;
        self.lens_floor = FLOATING_LENS_FLOOR;
        self
    }

    /// Floating, evenly glazed, with a menu's corners: the tray icon's menu.
    pub fn menu(self) -> Self {
        let mut frame = self.floating();
        frame.floor = MENU_FLOOR;
        frame.lens_floor = MENU_LENS_FLOOR;
        frame.radius = MENU_RADIUS;
        frame.even = true;
        frame
    }

    /// A round panel: Quick convert's ring.
    pub fn disc(self) -> Self {
        let mut frame = self.panel();
        frame.radius = f32::MAX;
        frame
    }

    /// Floating, evenly glazed and lighter, with the stash's corners: the window switcher.
    pub fn panel(self) -> Self {
        let mut frame = self.floating();
        frame.floor = PANEL_FLOOR;
        frame.lens_floor = PANEL_LENS_FLOOR;
        frame.even = true;
        frame
    }

    /// Whether the panel's glass can be separate petals ([`Self::float_petals`]).
    pub fn has_petals(&self) -> bool {
        self.lensed && self.backdrop.as_ref().is_some_and(DesktopGlass::can_cut)
    }

    pub fn float_petals(&self, petals: Petals, cx: &mut App) {
        if let Some(backdrop) = &self.backdrop {
            backdrop.shape().set_cut(Some(petals.into()), cx);
        }
    }

    /// The same glass with a panel's clear lens, for a window of at most `reach` (logical pixels),
    /// following the screen if `live`.
    pub fn with_panel_lens(mut self, reach: (f32, f32), live: bool, cx: &mut App) -> Self {
        if self.hwnd.is_some() {
            self.backdrop =
                (self.backdrop.take()).map(|backdrop| backdrop.with_panel_lens(reach, live, cx));
            self.clear = true;
        }
        self
    }

    /// The same glass as [`Self::hanging`], for the same text, floating: a panel in a corner.
    pub(super) fn cornered(self) -> Self {
        let mut frame = self.hanging().floating();
        frame.lens_floor = PALETTE_LENS_FLOOR;
        frame
    }

    /// The notch's lens for a floating window that can be dragged, at most `reach` (logical pixels):
    /// it follows the screen whatever the *Live glass* setting says, as a reading goes stale with the
    /// first move.
    pub(super) fn with_following_lens(mut self, reach: (f32, f32), cx: &mut App) -> Self {
        self.backdrop =
            (self.backdrop.take()).map(|backdrop| backdrop.with_floating_lens(reach, true, cx));
        self
    }

    /// A notch of its own hanging from the top edge, darker low down than the island's so the text
    /// there reads over any backdrop: the launcher and the clipboard palette.
    pub fn hanging(mut self) -> Self {
        self.black_until = PALETTE_BLACK_UNTIL;
        self.floor = STASH_FLOOR;
        self.lens_floor = PALETTE_LENS_FLOOR;
        self
    }

    /// The same glass with the open notch's lens, for a body of at most `size` (logical pixels),
    /// following the screen if `live`.
    pub fn with_hanging_lens(mut self, size: (f32, f32), live: bool, cx: &mut App) -> Self {
        // Its ears and its spring's overshoot, and what the bevel bends in from outside the edge.
        let reach = (size.0 + 2.0 * AROUND, size.1 + AROUND);
        self.backdrop =
            (self.backdrop.take()).map(|backdrop| backdrop.with_hanging_lens(reach, live, cx));
        self
    }

    /// Centre the floating window on `center` (physical screen pixels), on a monitor of `scale`.
    pub fn float_at(&mut self, center: (i32, i32), scale: f32) {
        self.place = Place::Floating { center, scale };
        self.applied = None;
    }

    /// Where the floating window is centred, in physical screen pixels.
    pub fn center(&self) -> Option<(i32, i32)> {
        match self.place {
            Place::Floating { center, .. } => Some(center),
            Place::Notch => None,
        }
    }

    /// The window was moved by Windows (its handle dragged as a caption): float from where it is
    /// now, rather than snapping back on the next frame, and move the glass's view of what is
    /// behind with it. Only a move counts, at the size last asked for: a resize still on its way
    /// would read as one.
    pub fn follow_window(&mut self, cx: &mut App) {
        let (
            Some(hwnd),
            Some((origin, size, false, notch, open, held)),
            Place::Floating { scale, .. },
        ) = (self.hwnd, self.applied, self.place)
        else {
            return;
        };
        let Some(r) = os::window_rect(hwnd) else {
            return;
        };
        let moved_to = (r.left, r.top);
        if (r.right - r.left, r.bottom - r.top) != size || moved_to == origin {
            return;
        }
        self.place = Place::Floating {
            center: (moved_to.0 + size.0 / 2, moved_to.1 + size.1 / 2),
            scale,
        };
        self.applied = Some((moved_to, size, false, notch, open, held));
        if let (Some(backdrop), Some(glass)) = (&self.backdrop, self.glass_outline) {
            let shape = backdrop.shape();
            cx.spawn(async move |_| shape.set(moved_to, size, scale, glass, Bar::default(), open))
                .detach();
        }
    }
}
