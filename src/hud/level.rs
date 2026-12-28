//! The volume's or the brightness' bar: Droppy's row of short dashes, lit up to the level. The light
//! runs along them to a new level rather than jumping there.

use std::time::Instant;

use gpui::{App, Window, div, prelude::*, px, rgba};
use model::hud::{SEGMENTS, lit};
use model::spring::{Spring, SpringConfig};

const DASH: f32 = 3.0;
const HEIGHT: f32 = 13.0;
const LIT: u32 = 0xffffffff;
const UNLIT: u32 = 0xffffff33;
/// The spring runs 0 to 100: its rest thresholds suit pixels, not shares.
const FULL: f32 = 100.0;

#[derive(IntoElement)]
pub(super) struct Level {
    name: &'static str,
    value: f32,
}

pub(super) fn level(name: &'static str, value: f32) -> Level {
    let value = value.clamp(0.0, 1.0);
    Level { name, value }
}

struct Light {
    reach: Spring,
    moving: Option<Instant>,
}

impl Light {
    /// Step it towards `value`: how far along the bar it is, and whether it still moves.
    fn step(&mut self, value: f32) -> (f32, bool) {
        self.reach.set_target(value * FULL);
        let now = Instant::now();
        let dt = (self.moving).map_or(1.0 / 60.0, |last| (now - last).as_secs_f32());
        self.moving = self.reach.step(dt).then_some(now);
        (self.reach.value / FULL, self.moving.is_some())
    }
}

impl RenderOnce for Level {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { name, value } = self;
        let light = window.use_keyed_state(name, cx, |_, _| Light {
            // Never past the level, which it would overstate.
            reach: Spring::new(value * FULL, SpringConfig::FOLD),
            moving: None,
        });
        let (reach, moving) = light.update(cx, |light, _| light.step(value));
        if moving {
            window.request_animation_frame();
        }
        let dashes = (0..SEGMENTS).map(|dash| {
            let color = if dash < lit(reach) { LIT } else { UNLIT };
            div().flex_1().h(px(DASH)).rounded_full().bg(rgba(color))
        });
        div()
            .flex_1()
            .h(px(HEIGHT))
            .flex()
            .items_center()
            .gap(px(3.0))
            .children(dashes)
    }
}
