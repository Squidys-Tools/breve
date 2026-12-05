//! The Stay Awake card, after Droppy's and Clock's timer: a mug that starts it, and beside it a
//! wheel of lengths in steps of ten minutes. Once started, a ring of ticks sweeps in around the
//! mug and the chosen length becomes the countdown, with Pause and Stop. The rules are in
//! `model::stay_awake`; the keeping is a power request (`win32::power`), held while it is on and
//! dropped when it pauses or goes off, so quitting breve lets the computer sleep again. A timed
//! stay books one timer for its end; the countdown and its ticks are redrawn only while the card is
//! drawn, and the motion only while it moves.

mod ring;
mod side;

use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, ClickEvent, Context, Div, MouseButton, Stateful, div,
    prelude::*, px,
};

use super::{Card, Effect, Kit, MenuItem, PeekLine, keep_press};
use crate::booking::Booking;
use crate::icons::Icon;
use crate::win32::power::KeepAwake;
use crate::{Island, log};
use model::glance::{Countdown, Glance};
use model::kit_options::{Kind, Opt, Values};
use model::stay_awake::{Awake, StayAwake, Switching, Turning, Wheel, clock};

pub(in crate::kits) const OPTIONS: &[Opt] = &[Opt {
    key: "screen",
    label: "Keep the screen on",
    line: "Off, the PC stays awake but the screen may turn off",
    kind: Kind::Switch { on: true },
}];

const WIDTH: f32 = 170.0;
const ORANGE: u32 = 0xff9f0a;
const GREEN: u32 = 0x30d158;
const WHITE: u32 = 0xffffff;
const TICKS: usize = 60;

#[derive(Default)]
pub struct State {
    stay: StayAwake,
    wheel: Wheel,
    turning: Turning,
    switching: Switching,
    /// How the stay last looked while on, for the countdown and ring to fade out from.
    parting: Option<Look>,
    /// Held exactly while `stay` is on, unless Windows refused it.
    request: Option<KeepAwake>,
    /// The request keeps the display on too.
    screen: bool,
    ticking: Booking,
    /// Bumped on every change, so only the latest end timer switches it off.
    generation: u64,
}

/// What the ring and the countdown show of a stay.
#[derive(Clone, Copy)]
struct Look {
    awake: Awake,
    left: Option<Duration>,
    lit: usize,
}

#[derive(Clone, Copy)]
enum Press {
    Start,
    Pause,
    Resume,
    Stop,
    Step(i32),
}

/// Its line in the tray icon's menu, off and on.
pub(crate) const MENU_LABELS: [&str; 2] = ["Sta&y awake", "Stop sta&ying awake"];

impl Kit for State {
    fn switched_off(&mut self, _cx: &mut Context<Island>) {
        self.stay.stop();
        self.sync();
    }

    /// A held request is made again with the screen's new say.
    fn configure(&mut self, values: &Values) {
        let screen = values.is_on("screen");
        if screen != self.screen {
            self.screen = screen;
            self.request = None;
            self.hold();
        }
    }

    /// A paused stay, and the time it has left.
    fn peek(&self, _cx: &mut Context<Island>) -> Option<PeekLine> {
        let Awake::Paused { left } = self.stay.awake() else {
            return None;
        };
        Some(PeekLine {
            icon: Icon::Coffee,
            color: ORANGE,
            text: "Stay Awake paused".into(),
            detail: Some(clock(left)),
        })
    }

    /// A stay that is on, counting down in the notch if it is timed.
    fn live(&self) -> Option<Glance> {
        match self.stay.awake() {
            Awake::On { ends } => Some(Glance::Countdown {
                what: Countdown::Awake,
                ends,
            }),
            Awake::Off | Awake::Paused { .. } => None,
        }
    }

    /// Start a stay as long as the wheel says, or end the one on.
    fn menu(&self) -> Vec<MenuItem> {
        let label = match self.stay.awake() {
            Awake::Off => MENU_LABELS[0],
            Awake::On { .. } | Awake::Paused { .. } => MENU_LABELS[1],
        };
        vec![MenuItem {
            label,
            icon: Icon::Coffee,
            action: 1,
        }]
    }

    fn chosen(&mut self, _action: u8, cx: &mut Context<Island>) -> Option<Effect> {
        let press = match self.stay.awake() {
            Awake::Off => Press::Start,
            Awake::On { .. } | Awake::Paused { .. } => Press::Stop,
        };
        self.press(press, cx);
        None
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
        let along = self.switching.progress(now);
        // `on` runs from 0, the off look, to 1, the on look.
        let (look, on) = match awake {
            Awake::Off => match self.parting {
                Some(parting) if along < 1.0 => (parting, 1.0 - along),
                Some(_) | None => (self.look(now), 0.0),
            },
            Awake::On { .. } | Awake::Paused { .. } => (self.look(now), along),
        };
        let side = div()
            .relative()
            .flex_1()
            .h_full()
            .when(on < 1.0, |side| {
                side.child(side::wheel(self.stay.length(), &self.turning, on, now, cx))
            })
            .when(on > 0.0, |side| {
                side.child(side::countdown(look.awake, look.left.map(clock), on, cx))
            })
            .children(
                self.switching
                    .moving(now)
                    .map(|count| frames("stay-awake-switch", count, model::stay_awake::SWITCH)),
            );
        div()
            .size_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(ring::ring(look, on, cx))
            .child(side)
            .into_any_element()
    }
}

impl State {
    fn look(&self, now: Instant) -> Look {
        Look {
            awake: self.stay.awake(),
            left: self.stay.remaining(now),
            lit: self.stay.lit(now, TICKS),
        }
    }

    fn press(&mut self, press: Press, cx: &mut Context<Island>) {
        let now = Instant::now();
        let before = self.look(now);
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
        self.switched(before, now);
        self.sync();
        self.book_end(now, cx);
        cx.notify();
    }

    /// Start the change between the off and on looks if the stay went from one to the other.
    fn switched(&mut self, before: Look, now: Instant) {
        let off = |awake| match awake {
            Awake::Off => true,
            Awake::On { .. } | Awake::Paused { .. } => false,
        };
        if off(before.awake) == off(self.stay.awake()) {
            return;
        }
        self.switching.switch(now);
        if off(self.stay.awake()) {
            self.parting = Some(before);
        }
    }

    /// Cancel any booked end, and hold the power request as the stay says.
    fn sync(&mut self) {
        self.generation += 1;
        self.hold();
    }

    /// Hold the power request while on, and only then: not while paused.
    fn hold(&mut self) {
        match (self.stay.is_on(), self.request.is_some()) {
            (true, false) => match KeepAwake::new(self.screen) {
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
                this.update_kit(cx, |stay: &mut State, visible, cx| {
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
        let before = self.look(now);
        if !self.stay.finish(now) {
            // Woken a hair early: wait out the rest.
            self.book_end(now, cx);
            return;
        }
        log("stay awake over");
        self.switched(before, now);
        self.sync();
        if visible {
            cx.notify();
        }
    }

    /// Redraw when the countdown next reads a new second, while the card is drawn.
    fn tick(&self, after: Duration, cx: &mut Context<Island>) {
        self.ticking.book(after, cx, |island, cx| {
            island.update_kits(cx, |_, visible, cx| {
                if visible {
                    cx.notify();
                }
                None
            });
        });
    }
}

/// An empty element that asks GPUI for a frame until `over` has passed: the card reads where its
/// motion is from the clock on each one. `count` makes each motion a fresh animation.
fn frames(id: &'static str, count: u64, over: Duration) -> impl IntoElement {
    div().with_animation((id, count as usize), Animation::new(over), |frames, _| {
        frames
    })
}

/// `from` and `to` as `0xrrggbbaa`, `share` of the way from one to the other.
fn mix(from: u32, to: u32, share: f32) -> u32 {
    (0..4).fold(0, |colour, byte| {
        let shift = byte * 8;
        let [from, to] = [from, to].map(|colour| ((colour >> shift) & 0xff) as f32);
        colour | (((from + (to - from) * share).round() as u32) << shift)
    })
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
            this.update_kit(cx, |stay: &mut State, _, cx| {
                stay.press(press, cx);
                None::<Effect>
            });
        }))
}
