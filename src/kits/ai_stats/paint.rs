//! What the AI stats card draws by hand: the daily history as columns and a limit's bar. Both
//! mix solid fills with a checkerboard of 2 px cells, which reads as a dithered shade without
//! a gradient or an image.

use gpui::{Bounds, Hsla, Pixels, Window, canvas, fill, point, prelude::*, px, rgba, size};

use super::{CLAUDE, CODEX};
use model::ai_stats::Tokens;

/// A cell of the checkerboard, in pixels.
const CELL: f32 = 2.0;
/// Between two columns of the history.
const GAP: f32 = 1.0;

pub(super) const HISTORY_HEIGHT: f32 = 32.0;
pub(super) const BAR_HEIGHT: f32 = 8.0;

fn tint(colour: u32, alpha: u8) -> Hsla {
    rgba(colour << 8 | u32::from(alpha)).into()
}

/// Every other cell of the rectangle from `left` to `right` and `top` to `bottom`, counted from
/// its bottom left so neighbouring rectangles share one grid.
fn checker(window: &mut Window, (left, right): (f32, f32), (top, bottom): (f32, f32), colour: Hsla) {
    let mut row = 0;
    let mut y = bottom;
    while y > top {
        let cell_top = (y - CELL).max(top);
        let mut x = left;
        let mut column = 0;
        while x < right {
            if (row + column) % 2 == 0 {
                let cell = Bounds::new(
                    point(px(x), px(cell_top)),
                    size(px(CELL.min(right - x)), px(y - cell_top)),
                );
                window.paint_quad(fill(cell, colour));
            }
            x += CELL;
            column += 1;
        }
        y = cell_top;
        row += 1;
    }
}

/// The last `days.len()` days as stacked columns, Claude's tokens under Codex's. The last
/// `live` columns are solid; the days before them are the same shapes hatched.
pub(super) fn history(days: Vec<Tokens>, live: usize) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let width: f32 = bounds.size.width.into();
            let (origin_x, origin_y): (f32, f32) = (bounds.origin.x.into(), bounds.origin.y.into());
            let floor = origin_y + HISTORY_HEIGHT;
            let peak = days.iter().map(|day| day.total()).max().unwrap_or(0);
            let pitch = width / days.len().max(1) as f32;
            let solid = days.len().saturating_sub(live);
            for (index, day) in days.iter().enumerate() {
                let left = origin_x + (index as f32 * pitch).round();
                let right = origin_x + ((index + 1) as f32 * pitch).round() - GAP;
                let total = day.total();
                if total == 0 {
                    let rest = Bounds::new(point(px(left), px(floor - 1.0)), size(px(right - left), px(1.0)));
                    window.paint_quad(fill(rest, tint(0xffffff, 0x26)));
                    continue;
                }
                let height = (total as f32 / peak as f32 * HISTORY_HEIGHT).round().max(3.0);
                let claude = (height * day.claude as f32 / total as f32).round();
                let top = floor - height;
                let seam = floor - claude;
                for (colour, from, to) in [(CODEX, top, seam), (CLAUDE, seam, floor)] {
                    if to <= from {
                        continue;
                    }
                    if index >= solid {
                        let block = Bounds::new(
                            point(px(left), px(from)),
                            size(px(right - left), px(to - from)),
                        );
                        window.paint_quad(fill(block, tint(colour, 0xff)));
                    } else {
                        checker(window, (left, right), (from, to), tint(colour, 0x8c));
                    }
                }
            }
        },
    )
    .w_full()
    .h(px(HISTORY_HEIGHT))
    .flex_shrink_0()
}

/// A limit's bar: what is left as a solid fill over a hatched track, with a tick where the
/// window's time has got to. A fill short of the tick is being spent faster than it comes.
pub(super) fn bar(left: f32, time_left: f32, colour: u32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let width: f32 = bounds.size.width.into();
            let (x, y): (f32, f32) = (bounds.origin.x.into(), bounds.origin.y.into());
            let reach = (width * left).round();
            checker(
                window,
                (x + reach, x + width),
                (y, y + BAR_HEIGHT),
                tint(colour, 0x59),
            );
            if reach > 0.0 {
                let fill_bounds =
                    Bounds::new(point(px(x), px(y)), size(px(reach), px(BAR_HEIGHT)));
                window.paint_quad(fill(fill_bounds, tint(colour, 0xe6)).corner_radii(px(2.0)));
            }
            let tick = (x + width * time_left).round().clamp(x + 1.0, x + width - 1.0);
            let mark = Bounds::new(
                point(px(tick - 1.0), px(y - 1.0)),
                size(px(2.0), px(BAR_HEIGHT + 2.0)),
            );
            window.paint_quad(fill(mark, tint(0xffffff, 0xff)));
        },
    )
    .w_full()
    .h(px(BAR_HEIGHT))
    .flex_shrink_0()
}
