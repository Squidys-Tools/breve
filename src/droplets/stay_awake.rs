//! The Stay Awake card, after Droppy's and Clock's timer: a ring of ticks around a mug that starts
//! it, and beside it a wheel of lengths in steps of ten minutes, or while it runs the countdown
//! with Pause and Stop. The rules are in `model::stay_awake`; the keeping is a power request
//! (`win32::power`), held while it is on and dropped when it pauses or goes off, so quitting topsy
//! lets the computer sleep again. A timed stay books one timer for its end; the countdown and its ticks
//! are redrawn only while the card is drawn.

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, ClickEvent, Context, Div, FontWeight, MouseButton,
    Pixels, ScrollWheelEvent, Stateful, Window, canvas, div, point, prelude::*, px, rgb, rgba,
};

use super::{Card, Droplet, Effect, keep_press};
use crate::booking::Booking;
use crate::icons::{self, Icon};
use crate::win32::power::KeepAwake;
use crate::{Island, log};
use model::stay_awake::{Awake, Length, StayAwake, TURN, Turning, Wheel, clock};

const WIDTH: f32 = 170.0;
const ORANGE: u32 = 0xff9f0a;
const GREEN: u32 = 0x30d158;
const WHITE: u32 = 0xffffff;
const RING: f32 = 80.0;
const TICKS: usize = 60;
/// Ticks stand on this circle and reach outwards, every fifth one further.
const TICK_FROM: f32 = 30.0;
const MINOR: (f32, f32) = (6.0, 1.3);
const MAJOR: (f32, f32) = (9.0, 2.2);
/// The grey disc behind Start, inside the ticks.
const DISC: f32 = 54.0;
const DISC_FILL: u32 = 0x7878802e;
/// A wheel row's height: five fill the card.
const ROW: f32 = super::CARD / 5.0;
/// A scroll notch in pixels, reading a line as eight: Windows scrolls three lines a notch.
const NOTCH: f32 = 24.0;

#[derive(Default)]
pub struct State {
    stay: StayAwake,
    wheel: Wheel,
    turning: Turning,
    /// Held exactly while `stay` is on, unless Windows refused it.
    request: Option<KeepAwake>,
    ticking: Booking,
    /// Bumped on every change, so only the latest end timer switches it off.
    generation: u64,
}

#[derive(Clone, Copy)]
enum Press {
    Start,
    Pause,
    Resume,
    Stop,
    Step(i32),
}

impl Droplet for State {
    fn switched_off(&mut self, _cx: &mut Context<Island>) {
        self.stay.stop();
        self.sync();
    }

    fn card(&self) -> Option<&dyn Card> {
        Some(self)
    }
}

impl Card for State {
    fn width(&self) -> f32 {
        WIDTH
    }

    fn render(&self, _visible: bool, cx: &mut Context<Island>) -> AnyElement {
        let now = Instant::now();
        if let Some(after) = self.stay.until_next_second(now) {
            self.tick(after, cx);
        }
        let awake = self.stay.awake();
        let side = match awake {
            Awake::Off => wheel(self.stay.length(), &self.turning, now, cx).into_any_element(),
            Awake::On { .. } | Awake::Paused { .. } => {
                countdown(awake, self.stay.remaining(now).map(clock), cx)
            }
        };
        div()
            .size_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(ring(awake, self.stay.lit(now, TICKS), cx))
            .child(side)
            .into_any_element()
    }
}

impl State {
    fn press(&mut self, press: Press, cx: &mut Context<Island>) {
        let now = Instant::now();
        match press {
            Press::Start => self.stay.start(now),
            Press::Pause => self.stay.pause(now),
            Press::Resume => self.stay.resume(now),
            Press::Stop => self.stay.stop(),
            Press::Step(by) => {
                if !self.stay.step(by, now) {
                    return;
                }
                self.turning.turn(by, now);
            }
        }
        log(&format!(
            "stay awake {:?} {:?}",
            self.stay.length(),
            self.stay.awake()
        ));
        self.sync();
        self.book_end(now, cx);
        cx.notify();
    }

    /// Hold the power request while on, and only then: not while paused.
    fn sync(&mut self) {
        self.generation += 1;
        match (self.stay.is_on(), self.request.is_some()) {
            (true, false) => match KeepAwake::new() {
                Ok(request) => self.request = Some(request),
                Err(error) => log(&format!("stay awake refused: {error}")),
            },
            (false, true) => self.request = None,
            (true, true) | (false, false) => {}
        }
    }

    /// Book a timed stay's end; `sync` cancelled any booked before.
    fn book_end(&mut self, now: Instant, cx: &mut Context<Island>) {
        let Awake::On { ends: Some(ends) } = self.stay.awake() else {
            return;
        };
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(ends.saturating_duration_since(now))
                .await;
            this.update(cx, |this, cx| {
                this.update_droplet(cx, |stay: &mut State, visible, cx| {
                    if stay.generation == generation {
                        stay.end(visible, cx);
                    }
                    None
                });
            })
            .ok();
        })
        .detach();
    }

    fn end(&mut self, visible: bool, cx: &mut Context<Island>) {
        let now = Instant::now();
        if !self.stay.finish(now) {
            // Woken a hair early: wait out the rest.
            self.book_end(now, cx);
            return;
        }
        log("stay awake over");
        self.sync();
        if visible {
            cx.notify();
        }
    }

    /// Redraw when the countdown next reads a new second, while the card is drawn.
    fn tick(&self, after: Duration, cx: &mut Context<Island>) {
        self.ticking.book(after, cx, |island, cx| {
            island.update_droplets(cx, |_, visible, cx| {
                if visible {
                    cx.notify();
                }
                None
            });
        });
    }
}

/// The ring of ticks, and inside it the mug: while off, the card's Start button; while on, the
/// share of time left.
fn ring(awake: Awake, lit: usize, cx: &mut Context<Island>) -> Stateful<Div> {
    let (word, colour, disc_fill) = match awake {
        Awake::Off => (Some("Start"), GREEN << 8 | 0xff, Some(DISC_FILL)),
        Awake::On { .. } => (None, ORANGE << 8 | 0xff, None),
        Awake::Paused { .. } => (None, ORANGE << 8 | 0x8c, Some(DISC_FILL)),
    };
    let disc = div()
        .size(px(DISC))
        .rounded_full()
        .when_some(disc_fill, |disc, fill| disc.bg(rgba(fill)))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(icons::icon(Icon::Coffee, 24.0, rgba(colour)))
        .children(word.map(|word| {
            div()
                .text_size(px(10.0))
                // GPUI's default line height (1.618) would push the mug off centre.
                .line_height(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgba(colour))
                .child(word)
        }));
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
                move |bounds, (), window, _| paint_ticks(bounds, awake, lit, window),
            )
            .absolute()
            .size_full(),
        )
        .child(disc);
    match awake {
        Awake::Off => pressable(ring, Press::Start, cx),
        Awake::On { .. } | Awake::Paused { .. } => ring,
    }
}

/// The ticks, grouped by look so each group is one path: off they are all grey; on, the first
/// `lit` clockwise from the top are orange and the rest a dim orange; paused, the lit ones dim too.
fn paint_ticks(bounds: Bounds<Pixels>, awake: Awake, lit: usize, window: &mut Window) {
    let centre = bounds.center();
    let lit_alpha = match awake {
        Awake::Off => None,
        Awake::On { .. } => Some(0xff),
        Awake::Paused { .. } => Some(0x8c),
    };
    for major in [false, true] {
        let (length, width) = if major { MAJOR } else { MINOR };
        for lit_group in [true, false] {
            let colour = match (lit_alpha, lit_group, major) {
                (None, _, false) => rgba(0x78788059),
                (None, _, true) => rgba(0x7878808c),
                (Some(alpha), true, _) => rgba(ORANGE << 8 | alpha),
                (Some(_), false, false) => rgba(ORANGE << 8 | 0x38),
                (Some(_), false, true) => rgba(ORANGE << 8 | 0x52),
            };
            let mut path = gpui::PathBuilder::stroke(px(width));
            let mut any = false;
            for tick in 0..TICKS {
                if (tick % 5 == 0) != major || (tick < lit || lit_alpha.is_none()) != lit_group {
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
                window.paint_path(path, colour);
            }
        }
    }
}

/// The lengths around the chosen one, on a wheel: the nearer a row is to the middle, the larger
/// and brighter. A click on a row turns the wheel to it, and so does scrolling; after a turn the
/// rows ease into place, redrawn only while they move.
fn wheel(
    chosen: Length,
    turning: &Turning,
    now: Instant,
    cx: &mut Context<Island>,
) -> Stateful<Div> {
    let offset = turning.offset(now);
    let middle = super::CARD / 2.0;
    let rows = (-3..=3).filter_map(|by: i32| {
        let length = chosen.step(by)?;
        let away = (by as f32 + offset).abs();
        let (size, alpha) = if away < 1.0 {
            (16.0 - 4.0 * away, 1.0 - 0.6 * away)
        } else if away < 2.0 {
            (12.0 - 1.5 * (away - 1.0), 0.4 - 0.22 * (away - 1.0))
        } else {
            (10.5, (0.18 * (3.0 - away)).max(0.0))
        };
        let row = div()
            .id(("stay-awake-length", (by + 3) as usize))
            .absolute()
            .left_0()
            .w_full()
            .top(px(middle + (by as f32 + offset - 0.5) * ROW))
            .h(px(ROW))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(size))
            .font_weight(if away < 0.5 {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            })
            .text_color(rgba(0xffffff00 | (alpha * 255.0) as u32))
            .child(length.label());
        Some(match by {
            0 => row,
            by => pressable(row, Press::Step(by), cx),
        })
    });
    // GPUI's animation element asks for frames until its time is up; the rows read where they
    // are from `turning` on each of them.
    let frames = turning.moving(now).map(|turn| {
        div().with_animation(
            ("stay-awake-turn", turn as usize),
            Animation::new(TURN),
            |frames, _| frames,
        )
    });
    div()
        .id("stay-awake-wheel")
        .relative()
        .flex_1()
        .h_full()
        .overflow_hidden()
        .children(rows)
        .children(frames)
        .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _window, cx| {
            cx.stop_propagation();
            let notches = f32::from(event.delta.pixel_delta(px(8.0)).y) / NOTCH;
            this.update_droplet(cx, |stay: &mut State, _, cx| {
                let by = stay.wheel.scroll(notches);
                if by != 0 {
                    stay.press(Press::Step(by), cx);
                }
                None::<Effect>
            });
        }))
}

/// The time left, or ∞ while on until switched off, and under it Pause or Resume, and Stop.
fn countdown(awake: Awake, left: Option<String>, cx: &mut Context<Island>) -> AnyElement {
    let (text, size) = match left {
        Some(left) if left.len() > 5 => (left, 22.0),
        Some(left) => (left, 24.0),
        None => ("∞".to_owned(), 30.0),
    };
    let (hold, colour) = match awake {
        Awake::On { ends: Some(_) } => (
            Some(capsule(
                "stay-awake-pause",
                Icon::Pause,
                ORANGE,
                Press::Pause,
                cx,
            )),
            0xffffffff,
        ),
        Awake::Paused { .. } => (
            Some(capsule(
                "stay-awake-resume",
                Icon::Play,
                GREEN,
                Press::Resume,
                cx,
            )),
            0xffffff73,
        ),
        Awake::On { ends: None } | Awake::Off => (None, 0xffffffff),
    };
    div()
        .flex_1()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(5.0))
        .child(
            div()
                .text_size(px(size))
                .line_height(px(size + 4.0))
                .font_weight(FontWeight::LIGHT)
                .text_color(rgba(colour))
                .child(text),
        )
        .child(div().flex().gap(px(4.0)).children(hold).child(capsule(
            "stay-awake-stop",
            Icon::Stop,
            WHITE,
            Press::Stop,
            cx,
        )))
        .into_any_element()
}

/// A small round-ended button: `icon` in `colour` on a tint of it, or white on grey.
fn capsule(
    id: &'static str,
    icon: Icon,
    colour: u32,
    press: Press,
    cx: &mut Context<Island>,
) -> Stateful<Div> {
    let tint = match colour {
        WHITE => 0x7878803d,
        colour => colour << 8 | 0x33,
    };
    let button = div()
        .id(id)
        .h(px(22.0))
        .w(px(30.0))
        .rounded_full()
        .bg(rgba(tint))
        .flex()
        .items_center()
        .justify_center()
        .child(icons::icon(icon, 10.0, rgb(colour)));
    pressable(button, press, cx)
}

/// Make `element` a button for `press`. The press stays inside the card: the island under it
/// neither starts a drag nor opens.
fn pressable(element: Stateful<Div>, press: Press, cx: &mut Context<Island>) -> Stateful<Div> {
    element
        .cursor_pointer()
        .hover(|style| style.opacity(0.8))
        .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            cx.stop_propagation();
            this.update_droplet(cx, |stay: &mut State, _, cx| {
                stay.press(press, cx);
                None::<Effect>
            });
        }))
}
