//! The look controls share: a faint face for what holds them, flat buttons, and the glass over a
//! list's chosen row. The controls that turn to glass are `gpui_glass::controls`.

use gpui::{Glass, StatefulInteractiveElement, Styled, px, rgba};
use gpui_glass::look;
use model::spring::Spring;

/// How much a sliding highlight trails, for each logical pixel a second, and the most.
const TRAIL: f32 = 0.014;
const MOST_TRAIL: f32 = 14.0;

/// What holds a choice, or is chosen among plain text: a faint even fill.
pub(crate) fn face<E: Styled>(element: E) -> E {
    element
        .bg(rgba(0xffffff1a))
        .border_1()
        .border_color(rgba(0x00000000))
}

/// The highlight of a list's chosen row while it slides there as `cursor` does, `height` tall: how
/// far down it is and how tall, stretched back the way it came.
pub(crate) fn trailing(cursor: &Spring, height: f32) -> (f32, f32) {
    let trail = (cursor.velocity * TRAIL).clamp(-MOST_TRAIL, MOST_TRAIL);
    (cursor.value - trail.max(0.0), height + trail.abs())
}

/// The clear glass of a list's chosen row: it bends the rows it slides over at its rim, and only
/// lights its edge at rest.
pub(crate) fn row_lens(corner_radius: f32) -> Glass {
    look().glass().corner_radius(px(corner_radius))
}

/// A button: an even, faint fill with no edge, as macOS's are on a dark panel. Glass is for what
/// is held and moves.
pub(crate) fn button<E: Styled + StatefulInteractiveElement>(element: E) -> E {
    unlit(element)
        .hover(|button| button.bg(rgba(0xffffff33)))
        .active(|button| button.bg(rgba(0xffffff47)))
}

/// A button that can't be pressed now.
pub(crate) fn unlit<E: Styled>(element: E) -> E {
    element.bg(rgba(0xffffff21))
}
