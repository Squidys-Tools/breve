//! The ring's petals: rounded wedges with even gaps between them, after Tangerine's wheel, faint on
//! the disc's glass. The one pointed at lies under a wedge of clear glass of the same shape.

use gpui::{
    AnyElement, FontWeight, PathBuilder, Pixels, Point, Rgba, Window, div, point, prelude::*, px,
};
use model::ring_menu::{Choice, Wedge, polar};

use super::hub::{glyph, words};
use crate::icons::icon;

/// The band the petals fill and the hub inside it, in logical pixels at full size.
pub(super) const INNER: f32 = 60.0;
pub(super) const OUTER: f32 = 138.0;
pub(super) const HUB: f32 = 52.0;
/// Half the even gap between petals, and their corners.
const HALF_GAP: f32 = 2.5;
const CORNER: f32 = 18.0;

pub(super) fn white(alpha: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha.clamp(0.0, 1.0),
    }
}

/// The petal between two angles, radians clockwise from the top, on a ring at `scale`.
pub(super) fn petal((from, to): (f32, f32), scale: f32) -> Wedge {
    Wedge {
        from,
        to,
        inner: INNER * scale,
        outer: OUTER * scale,
        half_gap: HALF_GAP * scale,
        corner: CORNER * scale,
    }
}

pub(super) fn corners(wedge: Wedge, centre: Point<Pixels>) -> impl Iterator<Item = Point<Pixels>> {
    (wedge.outline().into_iter()).map(move |(x, y)| point(centre.x + px(x), centre.y + px(y)))
}

pub(super) fn fill(wedge: Wedge, centre: Point<Pixels>, alpha: f32, window: &mut Window) {
    let mut path = PathBuilder::fill();
    path.add_polygon(&corners(wedge, centre).collect::<Vec<_>>(), true);
    if let Ok(path) = path.build() {
        window.paint_path(path, white(alpha));
    }
}

/// `from` moved `distance` out along `angle` (radians clockwise from the top).
pub(super) fn along(from: Point<Pixels>, distance: f32, angle: f32) -> Point<Pixels> {
    let (x, y) = polar(distance, angle);
    point(from.x + px(x), from.y + px(y))
}

/// A petal's icon and words, its middle at `at`.
pub(super) fn label(choice: Choice, at: Point<Pixels>, alpha: f32) -> AnyElement {
    let (name, second) = words(choice);
    let (width, height) = (76.0, 46.0);
    div()
        .absolute()
        .left(at.x - px(width / 2.0))
        .top(at.y - px(height / 2.0))
        .w(px(width))
        .h(px(height))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(3.0))
        .text_color(white(alpha))
        .children(glyph(choice).map(|glyph| icon(glyph, 20.0, white(alpha))))
        .child(
            div()
                .text_size(px(12.0))
                .line_height(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .child(name),
        )
        .children(second.map(|second| {
            div()
                .text_size(px(9.0))
                .line_height(px(10.0))
                .text_color(white(alpha * 0.7))
                .whitespace_nowrap()
                .child(second)
        }))
        .into_any_element()
}
