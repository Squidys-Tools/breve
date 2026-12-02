//! The ring's petals: rounded wedges with even gaps between them, after Tangerine's wheel. Each is
//! faint glass at rest and lights to near white under the pointer, pushed out a little toward it.

use std::f32::consts::{PI, TAU};

use gpui::{PathBuilder, Pixels, Point, Rgba, Window, point, px};

/// The band the petals fill and the hub inside it, in logical pixels at full size.
pub(super) const INNER: f32 = 60.0;
pub(super) const OUTER: f32 = 136.0;
pub(super) const HUB: f32 = 52.0;
/// How far a lit petal moves out toward the pointer.
pub(super) const PUSH: f32 = 5.0;
/// The even gap between petals, and their corners.
const GAP: f32 = 6.0;
const CORNER: f32 = 12.0;
/// A petal at rest and lit: its fill's alpha, and its edge's.
const REST: f32 = 0.085;
const LIT: f32 = 0.93;
const EDGE: f32 = 0.07;

pub(super) fn white(alpha: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha.clamp(0.0, 1.0),
    }
}

/// White text at rest, near black on a lit petal, `faded` by how far the petal is in.
pub(super) fn ink(lit: f32, alpha: f32) -> Rgba {
    let shade = 1.0 - 0.93 * lit.clamp(0.0, 1.0);
    Rgba {
        r: shade,
        g: shade,
        b: shade,
        a: alpha.clamp(0.0, 1.0),
    }
}

/// One petal as drawn this frame.
pub(super) struct Petal {
    /// Its middle, radians clockwise from the top, and its width.
    pub middle: f32,
    pub width: f32,
    /// The band's scale: the disc's, times how far the petal is in.
    pub scale: f32,
    /// How lit it is, 0 to 1, and how far in, which fades it.
    pub lit: f32,
    pub shown: f32,
}

impl Petal {
    /// Where it is centred: the ring's centre, moved out as it lights.
    pub fn centre(&self, ring: Point<Pixels>) -> Point<Pixels> {
        let push = PUSH * self.lit * self.scale;
        along(ring, push, self.middle)
    }

    pub fn paint(&self, ring: Point<Pixels>, window: &mut Window) {
        let centre = self.centre(ring);
        let band = (INNER * self.scale, OUTER * self.scale);
        let from = self.middle - self.width / 2.0;
        let to = from + self.width;
        let fill = REST + (LIT - REST) * self.lit;
        if let Ok(path) = outline(PathBuilder::fill(), centre, band, from, to).build() {
            window.paint_path(path, white(fill * self.shown));
        }
        let edge = outline(PathBuilder::stroke(px(1.0)), centre, band, from, to);
        if let Ok(path) = edge.build() {
            window.paint_path(path, white(EDGE * (1.0 - self.lit) * self.shown));
        }
    }
}

/// `point` moved `distance` out along `angle` (radians clockwise from the top).
pub(super) fn along(point_: Point<Pixels>, distance: f32, angle: f32) -> Point<Pixels> {
    point(
        point_.x + px(distance * angle.sin()),
        point_.y - px(distance * angle.cos()),
    )
}

/// A wedge of the band between `from` and `to`, its sides drawn `GAP / 2` in from the radii so
/// the gaps are even all the way out, its corners rounded. A wedge all the way round is a plain
/// ring.
fn outline(
    mut path: PathBuilder,
    centre: Point<Pixels>,
    (inner, outer): (f32, f32),
    from: f32,
    to: f32,
) -> PathBuilder {
    if inner <= 1.0 || outer <= inner + 1.0 {
        return path;
    }
    if to - from >= TAU - 1e-3 {
        for radius in [outer, inner] {
            let radii = point(px(radius), px(radius));
            path.move_to(along(centre, radius, 0.0));
            path.arc_to(radii, px(0.0), false, true, along(centre, radius, PI));
            path.arc_to(radii, px(0.0), false, true, along(centre, radius, 0.0));
            path.close();
        }
        return path;
    }
    let scale = outer / OUTER;
    let half_gap = GAP / 2.0 * scale;
    // The side's angle where it crosses `radius`: the side runs parallel to the radius at `edge`.
    let side = |edge: f32, radius: f32, sign: f32| {
        edge + sign * (half_gap / radius).clamp(-1.0, 1.0).asin()
    };
    let at = |radius: f32, angle: f32| along(centre, radius, angle);
    let inner_arc = inner * (to - from) - GAP * scale;
    let corner = (CORNER * scale)
        .min((outer - inner) / 3.0)
        .min(inner_arc.max(0.0) / 2.5);
    let (start, end) = ((from, 1.0), (to, -1.0));
    let side_at = |(edge, sign): (f32, f32), radius: f32| at(radius, side(edge, radius, sign));
    let arc_at = |(edge, sign): (f32, f32), radius: f32| {
        at(radius, side(edge, radius, sign) + sign * corner / radius)
    };
    let (outer_radii, inner_radii) = (point(px(outer), px(outer)), point(px(inner), px(inner)));
    path.move_to(side_at(start, outer - corner));
    path.curve_to(arc_at(start, outer), side_at(start, outer));
    path.arc_to(outer_radii, px(0.0), false, true, arc_at(end, outer));
    path.curve_to(side_at(end, outer - corner), side_at(end, outer));
    path.line_to(side_at(end, inner + corner));
    path.curve_to(arc_at(end, inner), side_at(end, inner));
    path.arc_to(inner_radii, px(0.0), false, false, arc_at(start, inner));
    path.curve_to(side_at(start, inner + corner), side_at(start, inner));
    path.close();
    path
}
