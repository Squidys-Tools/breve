//! The mug and the ring of ticks around it. Off, the mug sits on a grey disc and starts the stay;
//! on, the ticks sweep in clockwise from the top and count the time down.

use std::f32::consts::TAU;

use gpui::{
    Bounds, Context, Div, Pixels, Stateful, Window, canvas, div, point, prelude::*, px, rgba,
};

use super::{Look, ORANGE, Press, State, TICKS, WHITE, mix};
use crate::Island;
use crate::icons::{self, Icon};
use crate::kits::pressable;
use model::stay_awake::Awake;

const RING: f32 = 80.0;
/// Ticks stand on this circle and reach outwards, every fifth one further.
const TICK_FROM: f32 = 30.0;
const MINOR: (f32, f32) = (6.0, 1.3);
const MAJOR: (f32, f32) = (9.0, 2.2);
/// The grey disc behind the mug, inside the ticks.
const DISC: f32 = 54.0;
const DISC_FILL: u32 = 0x7878802e;
/// How bright a paused stay's lit ticks and mug are.
const PAUSED: u32 = 0x8c;

/// `on` runs from 0, a plain mug, to 1, the full ring.
pub(super) fn ring(look: Look, on: f32, cx: &mut Context<Island>) -> Stateful<Div> {
    let (colour, disc) = match look.awake {
        Awake::Off => (WHITE << 8 | 0xe6, DISC_FILL),
        Awake::On { .. } => (ORANGE << 8 | 0xff, mix(DISC_FILL, DISC_FILL & !0xff, on)),
        Awake::Paused { .. } => (ORANGE << 8 | PAUSED, DISC_FILL),
    };
    let colour = mix(WHITE << 8 | 0xe6, colour, on);
    let swept = (on * TICKS as f32).ceil() as usize;
    let awake = look.awake;
    let lit = look.lit;
    let ring = div()
        .id("stay-awake-ring")
        .relative()
        .size(px(RING))
        .flex_shrink_0()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| paint_ticks(bounds, awake, lit, swept, window),
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .size(px(DISC))
                .rounded_full()
                .bg(rgba(disc))
                .flex()
                .items_center()
                .justify_center()
                .child(icons::icon(Icon::Coffee, 24.0, rgba(colour))),
        );
    match awake {
        Awake::Off => pressable(ring, Press::Start, cx, State::press),
        Awake::On { .. } | Awake::Paused { .. } => ring,
    }
}

/// The first `swept` ticks clockwise from the top, grouped by look so each group is one path: the
/// first `lit` orange and the rest a dim orange, and paused the lit ones dim too.
fn paint_ticks(
    bounds: Bounds<Pixels>,
    awake: Awake,
    lit: usize,
    swept: usize,
    window: &mut Window,
) {
    let lit_alpha = match awake {
        Awake::Off => return,
        Awake::On { .. } => 0xff,
        Awake::Paused { .. } => PAUSED,
    };
    let centre = bounds.center();
    for major in [false, true] {
        let (length, width) = if major { MAJOR } else { MINOR };
        for lit_group in [true, false] {
            let alpha = match (lit_group, major) {
                (true, _) => lit_alpha,
                (false, false) => 0x38,
                (false, true) => 0x52,
            };
            let mut path = gpui::PathBuilder::stroke(px(width));
            let mut any = false;
            for tick in 0..swept.min(TICKS) {
                if (tick % 5 == 0) != major || (tick < lit) != lit_group {
                    continue;
                }
                let angle = tick as f32 / TICKS as f32 * TAU;
                let (sin, cos) = angle.sin_cos();
                let at =
                    |radius: f32| point(centre.x + px(radius * sin), centre.y - px(radius * cos));
                path.move_to(at(TICK_FROM));
                path.line_to(at(TICK_FROM + length));
                any = true;
            }
            if any && let Ok(path) = path.build() {
                window.paint_path(path, rgba(ORANGE << 8 | alpha));
            }
        }
    }
}
