//! The panel's and the cards' shapes: rounded boxes with the thumbnails cut out.

use gpui::{Background, PathBuilder, Pixels, Point, Window, point, px};

/// The thumbnails' cut-outs' corners, logical pixels.
pub(super) const THUMB_RADIUS: f32 = 6.0;

/// A box in logical pixels.
#[derive(Clone, Copy)]
pub(super) struct Outline {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// The panel or a card: a rounded box filled around its thumbnails, which are cut out with
/// rounded corners of their own (they show only where DWM draws under the window's drawing).
pub(super) struct Shape {
    pub outline: Outline,
    pub radius: f32,
    pub holes: Vec<Outline>,
    pub fill: Background,
}

impl Shape {
    pub fn paint(&self, origin: Point<Pixels>, window: &mut Window) {
        let mut path = PathBuilder::fill();
        rounded(&mut path, origin, self.outline, self.radius);
        for hole in &self.holes {
            rounded(&mut path, origin, *hole, THUMB_RADIUS);
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, self.fill);
        }
    }
}

/// `outline` with corners of `radius` as a closed subpath: the path is filled even-odd, so a
/// subpath inside another is a hole.
fn rounded(path: &mut PathBuilder, origin: Point<Pixels>, outline: Outline, radius: f32) {
    let Outline {
        left,
        top,
        right,
        bottom,
    } = outline;
    let r = radius
        .min((right - left) / 2.0)
        .min((bottom - top) / 2.0)
        .max(0.0);
    // A cubic's handles this far from the corner make a quarter circle.
    let k = r * 0.4477;
    let p = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
    path.move_to(p(left + r, top));
    path.line_to(p(right - r, top));
    path.cubic_bezier_to(p(right, top + r), p(right - k, top), p(right, top + k));
    path.line_to(p(right, bottom - r));
    path.cubic_bezier_to(
        p(right - r, bottom),
        p(right, bottom - k),
        p(right - k, bottom),
    );
    path.line_to(p(left + r, bottom));
    path.cubic_bezier_to(
        p(left, bottom - r),
        p(left + k, bottom),
        p(left, bottom - k),
    );
    path.line_to(p(left, top + r));
    path.cubic_bezier_to(p(left + r, top), p(left, top + k), p(left + k, top));
    path.close();
}
