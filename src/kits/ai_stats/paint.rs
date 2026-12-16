//! What the AI stats card draws by hand: the month as columns, the tokens by kind and a limit's
//! bar, dithered on the panel's grid.

use gpui::{Bounds, Pixels, Window, canvas, prelude::*, px, rgba};

use super::{CLAUDE, CODEX};
use crate::kits::panel::{Grid, tint};

pub(super) const HISTORY_HEIGHT: f32 = 30.0;
pub(super) const BAR_HEIGHT: f32 = 8.0;
pub(super) const KINDS_HEIGHT: f32 = 6.0;
/// A day with nothing: a short stub, so the month still reads as thirty days.
const IDLE: u32 = 0xffffff1f;
const TICK: u32 = 0xf3f3f3ff;

/// The days as stacked columns, Claude's share (cost or tokens) under Codex's. The last `live`
/// columns, the days the period counts, are solid; the days before them are the same shapes
/// dithered.
pub(super) fn history(days: Vec<(f64, f64)>, live: usize) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let grid = Grid::new(window);
            let width: f32 = bounds.size.width.into();
            let (origin_x, origin_y): (f32, f32) = (bounds.origin.x.into(), bounds.origin.y.into());
            let floor = origin_y + HISTORY_HEIGHT;
            let peak = (days.iter())
                .map(|(claude, codex)| claude + codex)
                .fold(0.0, f64::max);
            let pitch = width / days.len().max(1) as f32;
            let gap = (pitch * 0.3).clamp(1.0, 3.0);
            let solid = days.len().saturating_sub(live);
            for (index, (claude, codex)) in days.iter().enumerate() {
                let left = origin_x + index as f32 * pitch;
                let right = left + pitch - gap;
                let total = claude + codex;
                if total <= 0.0 {
                    grid.rect(
                        window,
                        (left, right),
                        (floor - 2.0, floor),
                        rgba(IDLE).into(),
                    );
                    continue;
                }
                let height = ((total / peak) as f32 * HISTORY_HEIGHT).max(3.0);
                let seam = floor - height * (claude / total) as f32;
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

/// One bar split into its parts' shares, each in its colour, a hairline apart.
pub(super) fn kinds(parts: Vec<(u64, u32)>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let grid = Grid::new(window);
            let width: f32 = bounds.size.width.into();
            let (x, y): (f32, f32) = (bounds.origin.x.into(), bounds.origin.y.into());
            let total: u64 = parts.iter().map(|(count, _)| count).sum();
            if total == 0 {
                grid.rect(
                    window,
                    (x, x + width),
                    (y, y + KINDS_HEIGHT),
                    rgba(IDLE).into(),
                );
                return;
            }
            let mut from = x;
            for (count, colour) in parts.iter().filter(|(count, _)| *count > 0) {
                let to = from + width * (*count as f32 / total as f32);
                let end = if to >= x + width - 0.5 { to } else { to - 1.0 };
                grid.rect(
                    window,
                    (from, end.max(from + 1.0)),
                    (y, y + KINDS_HEIGHT),
                    tint(*colour, 0xff),
                );
                from = to;
            }
        },
    )
    .w_full()
    .h(px(KINDS_HEIGHT))
    .flex_shrink_0()
}

/// A limit's bar: what is left as a solid fill over a dithered track, with a tick at how much
/// of the window is still to run. A fill that reaches past the tick is ahead of pace.
pub(super) fn bar(left: f32, time_left: f32, colour: u32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let grid = Grid::new(window);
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
