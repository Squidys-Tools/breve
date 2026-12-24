//! The volume's or the brightness' bar: a track filled up to a bead, which is a drop of glass while
//! the level changes and solid once it has held still.

use std::time::{Duration, Instant};

use gpui::{App, Context, Task, Window, div, prelude::*, px, relative, rgba};
use model::knob::Knob;

use crate::sheen;

/// The solid bead's size, and the track's thickness.
const BEAD: (f32, f32) = (20.0, 13.0);
const TRACK: f32 = 5.0;
/// About how far the bead goes, which only its stretch depends on.
const TRAVEL: f32 = 200.0;
/// How long the bead stays glass after the last change.
const SETTLE: Duration = Duration::from_millis(420);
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

struct Bead {
    knob: Knob,
    moving: Option<Instant>,
    settles: Option<Task<()>>,
}

impl Bead {
    fn new(value: f32) -> Self {
        Self {
            knob: Knob::new(value, TRAVEL, BEAD.0),
            moving: None,
            settles: None,
        }
    }

    /// Step it to `value`, glass until that has held still. Whether it moves.
    fn step(&mut self, value: f32, cx: &mut Context<Self>) -> bool {
        if self.settles.is_none() || self.knob.place() != value {
            self.knob.press(0.0, Some(value));
            self.settles = Some(cx.spawn(async move |bead, cx| {
                cx.background_executor().timer(SETTLE).await;
                // The HUD may have gone by then.
                bead.update(cx, |bead, cx| {
                    let place = bead.knob.place();
                    bead.knob.release(place);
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
        let bead = window.use_keyed_state(name, cx, |_, _| Bead::new(value));
        let drawn = bead.update(cx, |bead, cx| {
            if bead.step(value, cx) {
                window.request_animation_frame();
            }
            bead.knob.drawn()
        });
        let at = relative(drawn.at.clamp(0.0, 1.0));
        let track = div()
            .absolute()
            .top(px((BEAD.1 - TRACK) / 2.0))
            .w_full()
            .h(px(TRACK))
            .rounded_full()
            .bg(rgba(UNLIT));
        let middle = BEAD.0 / 2.0;
        // The bead's middle goes from half its width in to as far from the other end.
        let along = div()
            .absolute()
            .top_0()
            .left(px(middle))
            .right(px(middle))
            .h(px(BEAD.1))
            .child(
                (div().absolute().top_0().left(at).size_0()).child(sheen::knob(
                    BEAD,
                    (0.0, BEAD.1 / 2.0),
                    drawn,
                    0.0,
                )),
            );
        let filled = div()
            .absolute()
            .top(px((BEAD.1 - TRACK) / 2.0))
            .left_0()
            .right(px(middle))
            .h(px(TRACK))
            .child(
                (div().h_full().rounded_full().min_w(px(middle)))
                    .w(at)
                    .bg(rgba(0xffffffff)),
            );
        div()
            .flex_1()
            .relative()
            .h(px(BEAD.1))
            .child(track)
            .child(filled)
            .child(along)
    }
}
