//! The Spotless card, after Droppy's KeyWipe: lock the keyboard for a few minutes so the keys can
//! be wiped, with the screens dimmed or black. The rules are in `model::spotless`. While it lasts
//! `os::inputlock` keeps the keys from every app on Windows, a veil over each display (`veil`)
//! takes them on Wayland, and five quick presses of Escape end it. Nothing runs while it is off.

mod veil;

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, Rgba, Stateful, div, prelude::*,
    px, rgb, rgba,
};

use super::{Card, Effect, Kit, MenuItem, keep_press};
use crate::booking::Booking;
use crate::icons::{self, Icon};
use crate::{Island, log, os};
use model::focus::clock;
use model::kit_options::{Kind, Opt, Values};
use model::spotless::{ESCAPES, Spotless, Wipe};
use veil::{Update, Veil};

const WIDTH: f32 = 184.0;
const RED: u32 = 0xff453a;
const DIM: u32 = 0xffffff80;
const FAINT: u32 = 0xffffff14;
const STEP: f32 = 22.0;

pub(super) const OPTIONS: &[Opt] = &[Opt {
    key: "black",
    label: "Black out the screens",
    line: "Off, they are only dimmed",
    kind: Kind::Switch { on: true },
}];

#[derive(Default)]
pub struct State {
    spotless: Spotless,
    black: bool,
    ticking: Booking,
    /// Bumped on every start and stop, so only the latest wipe's timer and keys count.
    generation: u64,
    /// One per veil, each held open by its sender: dropping them closes the windows.
    veils: Vec<async_channel::Sender<Update>>,
}

#[derive(Clone, Copy)]
enum Press {
    Start,
    Adjust(i32),
}

/// Its line in the tray icon's menu.
const MENU: &str = "&Wipe the keyboard";

impl Kit for State {
    fn switched_off(&mut self, cx: &mut Context<Island>) {
        self.stop(cx);
    }

    fn configure(&mut self, values: &Values) {
        self.black = values.is_on("black");
    }

    fn card(&self) -> Option<&dyn Card> {
        Some(self)
    }

    fn menu(&self) -> Vec<MenuItem> {
        if self.spotless.is_locked() {
            return Vec::new();
        }
        vec![MenuItem {
            label: MENU,
            icon: Icon::Lock,
            action: 1,
        }]
    }

    fn chosen(&mut self, _action: u8, cx: &mut Context<Island>) -> Option<Effect> {
        self.press(Press::Start, cx);
        None
    }
}

impl State {
    fn press(&mut self, press: Press, cx: &mut Context<Island>) {
        match press {
            Press::Start => self.start(cx),
            Press::Adjust(steps) => {
                self.spotless.adjust(steps);
            }
        }
        cx.notify();
    }

    pub(crate) fn start(&mut self, cx: &mut Context<Island>) {
        let now = Instant::now();
        self.spotless.start(now);
        let Wipe::Locked { ends, .. } = self.spotless.wipe() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        log(&format!(
            "spotless locked for {} min",
            self.spotless.minutes()
        ));
        let (escapes, pressed) = async_channel::unbounded();
        os::inputlock::lock(ends, escapes.clone());
        let black = self.black;
        self.veils = (crate::veil::displays(cx).into_iter())
            .map(|display| {
                let (updates, heard) = async_channel::unbounded();
                let escapes = escapes.clone();
                let opening = crate::veil::open(cx, display, true, move |window, cx| {
                    Veil::new(black, ends, escapes, heard, window, cx)
                });
                cx.spawn(async move |_, _| {
                    if let Err(err) = opening.await {
                        eprintln!("breve: no veil: {err}");
                    }
                })
                .detach();
                updates
            })
            .collect();
        cx.spawn(async move |this, cx| {
            while pressed.recv().await.is_ok() {
                let current = this.update(cx, |island, cx| {
                    let mut current = false;
                    island.update_kit(cx, |wipe: &mut State, _, cx| {
                        current = wipe.generation == generation;
                        if current {
                            wipe.escaped(cx);
                        }
                        None
                    });
                    current
                });
                if !current.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(ends.saturating_duration_since(now))
                .await;
            this.update(cx, |island, cx| {
                island.update_kit(cx, |wipe: &mut State, _, cx| {
                    if wipe.generation == generation {
                        wipe.time_up(cx);
                    }
                    None
                });
            })
            .ok();
        })
        .detach();
    }

    /// An Escape was pressed: the veils say how many more, or the wipe is over.
    fn escaped(&mut self, cx: &mut Context<Island>) {
        match self.spotless.escape(Instant::now()) {
            Some(0) => self.stop(cx),
            Some(left) => {
                for veil in &self.veils {
                    veil.try_send(Update::Escape(left)).ok();
                }
            }
            None => {}
        }
    }

    fn time_up(&mut self, cx: &mut Context<Island>) {
        if self.spotless.finish(Instant::now()) {
            self.stop(cx);
            os::sound::chime();
        }
    }

    /// Give the keyboard back and close the veils. Safe to call with nothing locked.
    fn stop(&mut self, cx: &mut Context<Island>) {
        if self.spotless.is_locked() {
            log("spotless unlocked");
        }
        self.spotless.stop();
        self.generation += 1;
        self.veils.clear();
        os::inputlock::unlock();
        cx.notify();
    }
}

impl Card for State {
    fn width(&self) -> f32 {
        WIDTH
    }

    fn render(&self, _visible: bool, cx: &mut Context<Island>) -> AnyElement {
        let now = Instant::now();
        if let Some(after) = self.spotless.until_next_second(now) {
            self.tick(after, cx);
        }
        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(5.0))
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgba(DIM))
            .child(icons::icon(Icon::Lock, 12.0, rgba(DIM)))
            .child("Spotless");
        let body = if self.spotless.is_locked() {
            let left = clock(self.spotless.remaining(now));
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.0))
                .child(big(left))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgba(DIM))
                        .child(format!("Esc {ESCAPES} times to unlock")),
                )
        } else {
            let minutes = self.spotless.minutes();
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(self.step(-1, cx))
                .child(big(format!("{minutes} min")))
                .child(self.step(1, cx))
        };
        let start = div().flex().justify_center().child(button(
            "spotless-start",
            "Lock the keyboard",
            !self.spotless.is_locked(),
            cx,
        ));
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .py(px(2.0))
            .child(title)
            .child(body)
            .child(start)
            .into_any_element()
    }
}

impl State {
    fn step(&self, steps: i32, cx: &mut Context<Island>) -> Stateful<Div> {
        let (id, glyph) = if steps < 0 {
            ("spotless-less", Icon::Minus)
        } else {
            ("spotless-more", Icon::Add)
        };
        let base = div()
            .id(id)
            .size(px(STEP))
            .flex_shrink_0()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(FAINT))
            .child(icons::icon(glyph, 12.0, rgb(0xffffff)));
        if self.spotless.can_adjust(steps) {
            pressable(base, Press::Adjust(steps), cx)
        } else {
            base.opacity(0.3)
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

fn big(text: String) -> Div {
    div()
        .text_size(px(26.0))
        .line_height(px(30.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(RED))
        .child(text)
}

fn button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    cx: &mut Context<Island>,
) -> Stateful<Div> {
    let fill: Rgba = rgb(RED);
    let base = div()
        .id(id)
        .px(px(14.0))
        .h(px(26.0))
        .rounded_full()
        .bg(fill)
        .text_color(rgb(0xffffff))
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .whitespace_nowrap()
        .child(label);
    if enabled {
        pressable(base, Press::Start, cx)
    } else {
        base.opacity(0.3)
    }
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
            this.update_kit(cx, |wipe: &mut State, _, cx| {
                wipe.press(press, cx);
                None
            });
        }))
}
