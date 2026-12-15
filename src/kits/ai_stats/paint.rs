//! What the AI stats card draws by hand: the month as columns and a limit's bar. Both mix solid
//! fills with a checkerboard of two-pixel cells, which reads as a dithered shade without a
//! gradient or an image. Edges and cells snap to device pixels so the dither stays crisp at any
//! scale.

use gpui::{Bounds, Hsla, Pixels, Window, canvas, fill, point, prelude::*, px, rgba, size};

use super::{CLAUDE, CODEX};
use model::ai_stats::Tokens;

pub(super) const HISTORY_HEIGHT: f32 = 30.0;
pub(super) const BAR_HEIGHT: f32 = 8.0;
/// A day with nothing: a short stub, so the month still reads as thirty days.
const IDLE: u32 = 0xffffff1f;
const TICK: u32 = 0xf3f3f3ff;

fn tint(colour: u32, alpha: u8) -> Hsla {
    rgba(colour << 8 | u32::from(alpha)).into()
}

/// Logical pixels on the device's grid.
#[derive(Clone, Copy)]
struct Grid {
    scale: f32,
}

impl Grid {
    fn snap(self, logical: f32) -> f32 {
        (logical * self.scale).round() / self.scale
    }

    /// One cell of the checkerboard: two device pixels, or more on a dense screen.
    fn cell(self) -> f32 {
        (2.0 * self.scale).round().max(2.0) / self.scale
    }

    fn rect(
        self,
        window: &mut Window,
        (left, right): (f32, f32),
        (top, bottom): (f32, f32),
        colour: Hsla,
    ) {
        let (left, right, top, bottom) = (
            self.snap(left),
            self.snap(right),
            self.snap(top),
            self.snap(bottom),
        );
        if right > left && bottom > top {
            let bounds = Bounds::new(
                point(px(left), px(top)),
                size(px(right - left), px(bottom - top)),
            );
            window.paint_quad(fill(bounds, colour));
        }
    }

    /// Every other cell of a rectangle, counted from its bottom left so rectangles stacked on
    /// one another share one pattern.
    fn checker(
        self,
        window: &mut Window,
        (left, right): (f32, f32),
        (top, bottom): (f32, f32),
        colour: Hsla,
    ) {
        let cell = self.cell();
        let (left, right, top, bottom) = (
            self.snap(left),
            self.snap(right),
            self.snap(top),
            self.snap(bottom),
        );
        let mut row = 0;
        let mut y = bottom;
        while y > top + 0.01 {
            let cell_top = (y - cell).max(top);
            let mut x = left + if row % 2 == 0 { 0.0 } else { cell };
            while x < right - 0.01 {
                self.rect(window, (x, (x + cell).min(right)), (cell_top, y), colour);
                x += 2.0 * cell;
            }
            y = cell_top;
            row += 1;
        }
    }
}

/// The days as stacked columns, Claude's tokens under Codex's. The last `live` columns, the
/// days the page counts, are solid; the days before them are the same shapes dithered.
pub(super) fn history(days: Vec<Tokens>, live: usize) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let grid = Grid {
                scale: window.scale_factor(),
            };
            let width: f32 = bounds.size.width.into();
            let (origin_x, origin_y): (f32, f32) = (bounds.origin.x.into(), bounds.origin.y.into());
            let floor = origin_y + HISTORY_HEIGHT;
            let peak = days.iter().map(|day| day.total()).max().unwrap_or(0).max(1);
            let pitch = width / days.len().max(1) as f32;
            let gap = (pitch * 0.3).clamp(1.0, 3.0);
            let solid = days.len().saturating_sub(live);
            for (index, day) in days.iter().enumerate() {
                let left = origin_x + index as f32 * pitch;
                let right = left + pitch - gap;
                let total = day.total();
                if total == 0 {
                    grid.rect(
                        window,
                        (left, right),
                        (floor - 2.0, floor),
                        rgba(IDLE).into(),
                    );
                    continue;
                }
                let height = (total as f32 / peak as f32 * HISTORY_HEIGHT).max(3.0);
                let seam = floor - height * day.claude as f32 / total as f32;
                for (colour, from, to) in [(CODEX, floor - height, seam), (CLAUDE, seam, floor)] {
                    if index >= solid {
                        grid.rect(window, (left, right), (from, to), tint(colour, 0xff));
                    } else {
                        grid.checker(window, (left, right), (from, to), tint(colour, 0x99));
                    }
                }
            }
        },
    )
    .w_full()
    .h(px(HISTORY_HEIGHT))
    .flex_shrink_0()
}

/// A limit's bar: what is left as a solid fill over a dithered track, with a tick at how much
/// of the window is still to run. A fill that reaches past the tick is ahead of pace.
pub(super) fn bar(left: f32, time_left: f32, colour: u32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let grid = Grid {
                scale: window.scale_factor(),
            };
            let width: f32 = bounds.size.width.into();
            let (x, y): (f32, f32) = (bounds.origin.x.into(), bounds.origin.y.into());
            let reach = x + width * left;
            grid.checker(
                window,
                (reach, x + width),
                (y, y + BAR_HEIGHT),
                tint(colour, 0x66),
            );
            grid.rect(window, (x, reach), (y, y + BAR_HEIGHT), tint(colour, 0xff));
            let tick = (x + width * time_left).clamp(x + 1.0, x + width - 1.0);
            grid.rect(
                window,
                (tick - 1.0, tick + 1.0),
                (y - 2.0, y + BAR_HEIGHT + 2.0),
                rgba(TICK).into(),
            );
        },
    )
    .w_full()
    .h(px(BAR_HEIGHT))
    .flex_shrink_0()
}
