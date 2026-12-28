//! The look controls share: a faint face for what holds them, flat buttons, and how the
//! highlight of a list's chosen row slides. The controls that turn to glass are `gpui_glass::controls`.

use gpui::{Glass, StatefulInteractiveElement, Styled, rgba};
use gpui_glass::look as glass_look;
use model::spring::Spring;

use crate::look;

/// How much a sliding highlight trails, for each logical pixel a second, and the most.
const TRAIL: f32 = 0.014;
const MOST_TRAIL: f32 = 14.0;
/// The corners of a row that can be chosen, and of whatever lights it: one everywhere, for rows of
/// any height. Tiles are rounder.
pub(crate) const ROW_RADIUS: f32 = 10.0;
/// What darkens a button over a picture, and how much it blurs that at least.
const SMOKE: u32 = 0x00000073;
const LEAST_FROST: f32 = 0.35;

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

/// A button: an even, faint fill with no edge, as macOS's are on a dark panel. Glass is for what
/// is held and moves.
pub(crate) fn button<E: Styled + StatefulInteractiveElement>(element: E) -> E {
    unlit(element)
        .hover(|button| button.bg(rgba(0xffffff33)))
        .active(|button| button.bg(rgba(0xffffff47)))
}

/// The glass of a small button over a picture, smoked so that a white icon reads over any.
pub(crate) fn over_picture() -> Glass {
    glass_look()
        .glass()
        .tint(rgba(look::tint(SMOKE)))
        .frost(glass_look().drop_frost.max(LEAST_FROST))
}

/// A button that can't be pressed now.
pub(crate) fn unlit<E: Styled>(element: E) -> E {
    element.bg(rgba(0xffffff21))
}
