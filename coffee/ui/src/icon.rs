//! breve's icons, compiled from `assets/icons` by `build.rs` and drawn as outlines.

use coffee::*;

enum Segment {
    Move([f32; 2]),
    Line([f32; 2]),
    Curve([f32; 6]),
    Close,
}

use Segment::{Close, Curve, Line, Move};

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// The grid the icons are drawn on, and their line's width there.
const GRID: f32 = 24.0;
const LINE: f32 = 2.0;

/// `glyph`, `side` points square, in `color`.
pub fn icon(glyph: Icon, side: f32, color: Color) -> Node {
    canvas(move |c, bounds| {
        let scale = side / GRID;
        let at = |x: f32, y: f32| pt(bounds.x + x * scale, bounds.y + y * scale);
        let (stroked, segments) = outline(glyph);
        let mut path = Path::new();
        for segment in segments {
            match *segment {
                Move([x, y]) => path.move_to(at(x, y)),
                Line([x, y]) => path.line_to(at(x, y)),
                Curve([ax, ay, bx, by, x, y]) => path.cubic_to(at(ax, ay), at(bx, by), at(x, y)),
                Close => path.close(),
            };
        }
        if stroked {
            let line = Stroke::new(LINE * scale).cap(Cap::Round).join(Join::Round);
            c.stroke_with(&path, &line, color);
        } else {
            c.fill(&path, color);
        }
    })
    .w(side)
    .h(side)
    .shrink(0.0)
}
