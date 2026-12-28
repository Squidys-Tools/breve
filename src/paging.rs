//! What the strips that turn a whole page at a time share, the kits' and the ledge's: reading a scroll
//! over one, and the dot each page has.

use std::time::Instant;

use gpui::{App, ElementId, ScrollDelta, ScrollEvent, Stateful, Window, div, prelude::*, px, rgba};

use model::pages::{Pages, Scrolled};

pub(crate) const DOT: f32 = 6.0;
/// A dot and the room around it, so it is easier to hit.
pub(crate) const DOT_CELL: f32 = 12.0;
/// How much wider a dot is at its most swollen.
const SWELL: f32 = 4.0;
const SHOWN: f32 = 0.9;
const OTHER: f32 = 0.3;

/// A scroll over a strip of `count` pages: true if it turned one. A strip that takes the scroll keeps
/// it from the island, which turns its own page with what is left past either end.
pub(crate) fn scroll(
    pages: &mut Pages,
    count: usize,
    event: &ScrollEvent,
    window: &Window,
    cx: &mut App,
) -> bool {
    let delta = event
        .delta
        .pixel_delta(window.line_height(), window.viewport_size());
    let notch = match event.delta {
        ScrollDelta::Lines(_) | ScrollDelta::Pages(_) => true,
        ScrollDelta::Pixels(_) => false,
    };
    let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
    match pages.scroll(dx, dy, notch, count, Instant::now()) {
        Scrolled::Turned => {
            cx.stop_propagation();
            true
        }
        Scrolled::Kept => {
            cx.stop_propagation();
            false
        }
        Scrolled::Passed => false,
    }
}

/// A page's dot in a cell `cell` wide, brighter while its page shows and as it swells, 0 to 1.
pub(crate) fn dot(
    id: impl Into<ElementId>,
    cell: f32,
    shown: bool,
    swell: f32,
) -> Stateful<gpui::Div> {
    let alpha = if shown { SHOWN } else { OTHER };
    let alpha = alpha + (1.0 - alpha) * swell;
    div()
        .id(id)
        .w(px(cell))
        .h(px(DOT_CELL))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            div()
                .size(px(DOT + SWELL * swell))
                .flex_none()
                .rounded_full()
                .bg(rgba(0xffffff00 | (alpha * 255.0).round() as u32)),
        )
}
