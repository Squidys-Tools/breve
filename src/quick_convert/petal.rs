//! The ring's petals: words on the disc's bare glass with a faint line between each two. The one
//! pointed at lies under a petal of clear glass, which rests as a round drop in the ring's middle
//! and flows out of it.

use gpui::{
    AnyElement, Background, FontWeight, PathBuilder, Pixels, Point, Rgba, Window, div,
    linear_color_stop, linear_gradient, point, prelude::*, px,
};
use model::glide::Place;
use model::petal::{Wedge, curved, flowing, polar};
use model::ring_menu::Choice;

use super::hub::{glyph, words};
use crate::icons::icon;

/// The band the petals fill and the hub inside it, in logical pixels at full size.
pub(super) const INNER: f32 = 60.0;
pub(super) const OUTER: f32 = 138.0;
pub(super) const HUB: f32 = 52.0;
/// Half the even gap between petals, and their corners.
pub(super) const HALF_GAP: f32 = 2.5;
pub(super) const CORNER: f32 = 18.0;
/// How much the glass's face adds: white, or the file's colours.
const FACE: f32 = 0.22;
const TINTED: f32 = 0.34;

pub(super) fn white(alpha: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha.clamp(0.0, 1.0),
    }
}

/// The petal between two angles, radians clockwise from the top, on a ring at `scale`.
fn petal((from, to): (f32, f32), scale: f32) -> Wedge {
    Wedge {
        from,
        to,
        inner: INNER * scale,
        outer: OUTER * scale,
        half_gap: HALF_GAP * scale,
        corner: CORNER * scale,
    }
}

/// The glass at `place`, whose sides are hundredths of a radian across and hundredths of the way out
/// down, reaching `reach` past its petal.
pub(super) fn drop(
    place: Place,
    scale: f32,
    reach: f32,
    centre: Point<Pixels>,
) -> Vec<Point<Pixels>> {
    let sides = (place.left / 100.0, (place.left + place.width) / 100.0);
    let out = (place.top / 100.0, (place.top + place.height) / 100.0);
    let wedge = petal(sides, scale).grown(reach * scale);
    (flowing(wedge, (HUB + reach) * scale, out).into_iter())
        .map(|(x, y)| point(centre.x + px(x), centre.y + px(y)))
        .collect()
}

/// The glass's face: white, or the file's colours from one end to the other.
pub(super) fn face(colours: Option<[[f32; 3]; 2]>, alpha: f32) -> Background {
    match colours {
        None => white(alpha * FACE).into(),
        Some(colours) => {
            let [from, to] = colours.map(|[r, g, b]| Rgba {
                r,
                g,
                b,
                a: alpha * TINTED,
            });
            linear_gradient(
                135.0,
                linear_color_stop(from, 0.1),
                linear_color_stop(to, 0.9),
            )
        }
    }
}

/// Fill the glass's outline as the glass itself curves through it.
pub(super) fn fill(corners: &[Point<Pixels>], face: Background, window: &mut Window) {
    let points: Vec<_> = (corners.iter())
        .map(|at| (f32::from(at.x), f32::from(at.y)))
        .collect();
    let mut path = PathBuilder::fill();
    let Some(last) = corners.last() else {
        return;
    };
    path.move_to(*last);
    for curve in curved(&points) {
        let [one, other, to] = curve.map(|(x, y)| point(px(x), px(y)));
        path.cubic_bezier_to(to, one, other);
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, face);
    }
}

/// The line between two petals, at `angle`.
pub(super) fn line(centre: Point<Pixels>, angle: f32, scale: f32, alpha: f32, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(1.0));
    path.move_to(along(centre, (INNER + 8.0) * scale, angle));
    path.line_to(along(centre, (OUTER - 8.0) * scale, angle));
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
