//! The volume's or the brightness' bar: Droppy's row of short dashes, lit up to the level. While it
//! changes, a drop of glass runs along with it and the dashes swell under it; then it melts away.

use std::time::{Duration, Instant};

use gpui::{App, Context, Glass, Task, Window, div, prelude::*, px, relative, rgba};
use model::hud::{SEGMENTS, lit, swell};
use model::knob::Knob;

use crate::sheen;

/// The drop's size before it swells, and the dashes' thickness, bare and under it.
const DROP: (f32, f32) = (17.0, 11.0);
const DASH: (f32, f32) = (3.0, 7.0);
const HEIGHT: f32 = 13.0;
/// About how far the drop goes, which only its stretch depends on.
const TRAVEL: f32 = 200.0;
/// How long the drop stays after the last change.
const SETTLE: Duration = Duration::from_millis(420);
const LIT: u32 = 0xffffffff;
const UNLIT: u32 = 0xffffff33;

#[derive(IntoElement)]
pub(super) struct Level {
    name: &'static str,
    value: f32,
}

pub(super) fn level(name: &'static str, value: f32) -> Level {
    let value = value.clamp(0.0, 1.0);
    Level { name, value }
}

struct Drop {
    knob: Knob,
    moving: Option<Instant>,
    settles: Option<Task<()>>,
}

impl Drop {
    fn new(value: f32) -> Self {
        Self {
            knob: Knob::new(value, TRAVEL, DROP.0),
            moving: None,
            settles: None,
        }
    }

    /// Step it to `value`, glass until that has held still. Whether it moves.
    fn step(&mut self, value: f32, cx: &mut Context<Self>) -> bool {
        if self.settles.is_none() || self.knob.place() != value {
            self.knob.press(0.0, Some(value));
            self.settles = Some(cx.spawn(async move |drop, cx| {
                cx.background_executor().timer(SETTLE).await;
                // The HUD may have gone by then.
                drop.update(cx, |drop, cx| {
                    let place = drop.knob.place();
                    drop.knob.release(place);
                    cx.notify();
                })
                .ok();
            }));
        }
        let now = Instant::now();
        let dt = (self.moving).map_or(1.0 / 60.0, |last| (now - last).as_secs_f32());
        self.moving = self.knob.step(dt).then_some(now);
        self.moving.is_some()
    }
}

impl RenderOnce for Level {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { name, value } = self;
        let drop = window.use_keyed_state(name, cx, |_, _| Drop::new(value));
        let drawn = drop.update(cx, |drop, cx| {
            if drop.step(value, cx) {
                window.request_animation_frame();
            }
            drop.knob.drawn()
        });
        let at = drawn.at.clamp(0.0, 1.0);
        let dashes = (0..SEGMENTS).map(|dash| {
            let swelled = swell(dash, at) * drawn.glass;
            let height = DASH.0 + (DASH.1 - DASH.0) * swelled;
            let color = if dash < lit(at) { LIT } else { UNLIT };
            div().flex_1().h(px(height)).rounded_full().bg(rgba(color))
        });
        let (width, height) = (DROP.0 * drawn.width, DROP.1 * drawn.height);
        let glass = (drawn.glass > 0.0).then(|| {
            (div().absolute().left(relative(at)).top(px(HEIGHT / 2.0))).child(
                div()
                    .absolute()
                    .left(px(-width / 2.0))
                    .top(px(-height / 2.0))
                    .w(px(width))
                    .h(px(height))
                    .child(
                        Glass::default()
                            .tint(rgba(sheen::LENS))
                            .opacity(drawn.glass),
                    ),
            )
        });
        div()
            .flex_1()
            .relative()
            .h(px(HEIGHT))
            .flex()
            .items_center()
            .gap(px(3.0))
            .children(dashes)
            .children(glass)
    }
}
