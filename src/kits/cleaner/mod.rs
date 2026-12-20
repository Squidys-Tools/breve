//! The Cleaner card, after Droppy's: look through the places apps keep caches and temporary files
//! in, show what each kind holds, and move what is ticked to the trash. Nothing is read until
//! *Scan* is pressed, and nothing is removed until *Move to Trash* is. The rules are in
//! `model::cleaner`; the reading and moving run on a thread of their own (`scan`).

mod scan;

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, Stateful, div, prelude::*, px,
    rgb, rgba,
};

use super::{Card, Kit, keep_press};
use crate::icons::{self, Icon};
use crate::log::LogErr;
use crate::{Island, log};
use model::cleaner::{Category, Outcome, Report, progress};
use model::transform::size;
use scan::Tally;

const WIDTH: f32 = 300.0;
const ACCENT: u32 = 0x64d2ff;
const DIM: u32 = 0xffffff80;
const FAINT: u32 = 0xffffff14;
/// How often a running scan's count is redrawn.
const TICK: Duration = Duration::from_millis(250);

enum Stage {
    Idle,
    Scanning(Arc<Tally>),
    Ready(Report),
    Cleaning,
    Done(Outcome),
}

pub struct State {
    stage: Stage,
    /// Bumped on every change of stage, so only the latest thread's answer is taken.
    generation: u64,
}

impl Default for State {
    fn default() -> Self {
        State {
            stage: Stage::Idle,
            generation: 0,
        }
    }
}

#[derive(Clone, Copy)]
enum Press {
    Scan,
    Stop,
    Toggle(Category),
    Clean,
}

impl Kit for State {
    /// Whatever it was doing is dropped: a scan stops, a thread still moving files finishes them
    /// unseen.
    fn switched_off(&mut self, _cx: &mut Context<Island>) {
        if let Stage::Scanning(tally) = &self.stage {
            tally.stop();
        }
        self.generation += 1;
        self.stage = Stage::Idle;
    }

    fn card(&self) -> Option<&dyn Card> {
        Some(self)
    }
}

impl State {
    fn press(&mut self, press: Press, cx: &mut Context<Island>) {
        match (press, &mut self.stage) {
            (Press::Scan, Stage::Idle | Stage::Ready(_) | Stage::Done(_)) => self.scan(cx),
            (Press::Stop, Stage::Scanning(tally)) => {
                tally.stop();
                self.generation += 1;
                self.stage = Stage::Idle;
            }
            (Press::Toggle(category), Stage::Ready(report)) => report.toggle(category),
            (Press::Clean, Stage::Ready(report)) => {
                let places = report.chosen_places();
                if !places.is_empty() {
                    self.clean(places, cx);
                }
            }
            (Press::Scan | Press::Stop | Press::Toggle(_) | Press::Clean, _) => {}
        }
        cx.notify();
    }

    fn scan(&mut self, cx: &mut Context<Island>) {
        let tally = Arc::new(Tally::default());
        let counted = tally.clone();
        self.work(
            Stage::Scanning(tally),
            "breve-cleaner-scan",
            cx,
            move || scan::scan(&counted),
            |report| match report {
                Some(report) => {
                    log(&format!("cleaner found {} bytes", report.chosen_bytes()));
                    Stage::Ready(report)
                }
                None => Stage::Idle,
            },
        );
    }

    fn clean(&mut self, places: Vec<model::cleaner::Found>, cx: &mut Context<Island>) {
        self.work(
            Stage::Cleaning,
            "breve-cleaner-clean",
            cx,
            move || scan::clean(&places),
            |outcome| {
                log(&format!(
                    "cleaner moved {} bytes, {} left",
                    outcome.freed, outcome.failed
                ));
                Stage::Done(outcome)
            },
        );
    }

    /// Show `stage` while `job` runs on a thread, then `finish` what it made. A scan's count is
    /// redrawn as it grows; a thread that dies without an answer leaves the card where it started.
    fn work<T: Send + 'static>(
        &mut self,
        stage: Stage,
        name: &str,
        cx: &mut Context<Island>,
        job: impl FnOnce() -> T + Send + 'static,
        finish: impl FnOnce(T) -> Stage + 'static,
    ) {
        self.generation += 1;
        let generation = self.generation;
        let (sender, receiver) = async_channel::bounded(1);
        let spawned = thread::Builder::new().name(name.into()).spawn(move || {
            sender.send_blocking(job()).log_err();
        });
        if let Err(err) = spawned {
            eprintln!("breve: no cleaner thread: {err}");
            return;
        }
        self.stage = stage;
        cx.spawn(async move |this, cx| {
            let mut shown = None;
            while receiver.is_empty() && !receiver.is_closed() {
                cx.background_executor().timer(TICK).await;
                let mut current = false;
                let updated = this.update(cx, |island, cx| {
                    island.update_kit(cx, |cleaner: &mut State, visible, cx| {
                        current = cleaner.generation == generation;
                        if current
                            && let Stage::Scanning(tally) = &cleaner.stage
                            && visible
                            && shown != Some(tally.so_far())
                        {
                            shown = Some(tally.so_far());
                            cx.notify();
                        }
                        None
                    });
                });
                if updated.is_err() || !current {
                    return;
                }
            }
            let made = receiver.try_recv().ok();
            this.update(cx, |island, cx| {
                island.update_kit(cx, |cleaner: &mut State, visible, cx| {
                    if cleaner.generation == generation {
                        cleaner.stage = match made {
                            Some(made) => finish(made),
                            None => Stage::Idle,
                        };
                        if visible {
                            cx.notify();
                        }
                    }
                    None
                });
            })
            .ok();
        })
        .detach();
    }
}

impl Card for State {
    fn width(&self) -> f32 {
        WIDTH
    }

    fn render(&self, _visible: bool, cx: &mut Context<Island>) -> AnyElement {
        let body = match &self.stage {
            Stage::Idle => intro(
                "Caches and temporary files",
                "Look through the places apps keep what they can make again",
                Some(("Scan", Press::Scan)),
                cx,
            ),
            Stage::Scanning(tally) => {
                let (entries, bytes) = tally.so_far();
                intro(
                    "Looking…",
                    &progress(entries, bytes),
                    Some(("Stop", Press::Stop)),
                    cx,
                )
            }
            Stage::Ready(report) if report.is_empty() => intro(
                "Nothing to clean",
                "No caches or temporary files worth moving",
                Some(("Scan again", Press::Scan)),
                cx,
            ),
            Stage::Ready(report) => review(report, cx),
            Stage::Cleaning => intro("Moving to the Trash…", "This can take a moment", None, cx),
            Stage::Done(outcome) => done(outcome, cx),
        };
        div()
            .size_full()
            .flex()
            .flex_row()
            .items_center()
            .child(body)
            .into_any_element()
    }
}

/// A heading, a line under it and, if there is one, a button.
fn intro(
    title: &str,
    line: &str,
    button: Option<(&'static str, Press)>,
    cx: &mut Context<Island>,
) -> Div {
    let mut text = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(
            div()
                .text_size(px(14.0))
                .line_height(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
        )
        .child(
            div()
                .text_size(px(11.0))
                .line_height(px(14.0))
                .text_color(rgba(DIM))
                .child(line.to_owned()),
        );
    if let Some((label, press)) = button {
        text = text.child(div().mt(px(6.0)).flex().child(pill(label, press, true, cx)));
    }
    div()
        .size_full()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .size(px(44.0))
                .flex_shrink_0()
                .rounded_full()
                .bg(rgba(FAINT))
                .flex()
                .items_center()
                .justify_center()
                .child(icons::icon(Icon::Delete, 22.0, rgb(ACCENT))),
        )
        .child(text)
}

/// What a scan found: a row to tick for each kind, and the total with the button.
fn review(report: &Report, cx: &mut Context<Island>) -> Div {
    let rows = report
        .categories()
        .into_iter()
        .map(|category| row(category, report, cx));
    let total = report.chosen_bytes();
    div()
        .size_full()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(14.0))
        .child(div().flex_1().flex().flex_col().gap(px(2.0)).children(rows))
        .child(
            div()
                .w(px(96.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(20.0))
                        .line_height(px(24.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ACCENT))
                        .child(size(total)),
                )
                .child(
                    div()
                        .mb(px(6.0))
                        .text_size(px(10.0))
                        .line_height(px(12.0))
                        .text_color(rgba(DIM))
                        .child("to the Trash"),
                )
                .child(pill("Clean", Press::Clean, total > 0, cx)),
        )
}

fn row(category: Category, report: &Report, cx: &mut Context<Island>) -> Stateful<Div> {
    let chosen = report.is_chosen(category);
    let check = div()
        .size(px(14.0))
        .flex_shrink_0()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center();
    let check = if chosen {
        check
            .bg(rgb(ACCENT))
            .child(icons::icon(Icon::Tick, 9.0, rgb(0x000000)))
    } else {
        check.border_1().border_color(rgba(0xffffff4d))
    };
    let line = div()
        .id(("cleaner-row", category as usize))
        .h(px(22.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .text_size(px(11.0))
        .child(check)
        .child(div().flex_1().whitespace_nowrap().child(category.label()))
        .child(
            div()
                .text_color(rgba(DIM))
                .whitespace_nowrap()
                .child(size(report.bytes(category))),
        );
    pressable(line, Press::Toggle(category), cx)
}

fn done(outcome: &Outcome, cx: &mut Context<Island>) -> Div {
    let line = match outcome.failed {
        0 => "In the Trash, until you empty it".to_owned(),
        1 => "1 item was in use and stayed".to_owned(),
        left => format!("{left} items were in use and stayed"),
    };
    intro(
        &format!("Moved {}", size(outcome.freed)),
        &line,
        Some(("Scan again", Press::Scan)),
        cx,
    )
}

fn pill(
    label: &'static str,
    press: Press,
    enabled: bool,
    cx: &mut Context<Island>,
) -> Stateful<Div> {
    let base = div()
        .id(label)
        .px(px(12.0))
        .h(px(24.0))
        .rounded_full()
        .bg(rgb(ACCENT))
        .text_color(rgb(0x000000))
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .whitespace_nowrap()
        .child(label);
    if enabled {
        pressable(base, press, cx)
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
            this.update_kit(cx, |cleaner: &mut State, _, cx| {
                cleaner.press(press, cx);
                None
            });
        }))
}
