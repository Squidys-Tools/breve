//! The AI stats card, after Droppy's: a paper receipt of your time with coding agents, the
//! tokens they used, what Claude's would have cost at API prices, and your streak. A click turns
//! it from today to the last 7 days, the last 30, then Codex's plan limits when Codex reports them.
//! The transcripts are read on a thread of their own when the Widgets page shows (`scan`), at most
//! every [`RESCAN`]; the rules are in `model::ai_stats`.

mod scan;

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Div, FontWeight, MouseButton, Pixels, Window, canvas,
    div, fill, point, prelude::*, px, rgb, rgba, size,
};

use super::{Card, Droplet, keep_press};
use crate::icons::{self, Icon};
use crate::log::LogErr;
use crate::win32::clock;
use crate::{Island, log};
use model::ai_stats::{Limit, Period, Receipt, dollars, tokens, worked};
use scan::Scanner;

const WIDTH: f32 = 196.0;
/// The transcripts are read again when the Widgets page shows this long after the last read.
const RESCAN: Duration = Duration::from_secs(30);
const MONO: &str = "Consolas";
const PAPER: u32 = 0xf4f1ea;
const INK: u32 = 0x1d1d1f;
const FADED: u32 = 0x86868b;
/// The torn edge's teeth.
const TOOTH: f32 = 8.0;
const EDGE: f32 = 4.0;

/// Which side of the receipt shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Period(Period),
    Limits,
}

pub struct State {
    page: Page,
    receipt: Option<Receipt>,
    /// Home between reads; out on the reading thread while one runs.
    scanner: Option<Scanner>,
    scanned: Option<Instant>,
    /// Bumped when switched off, so a read that was running then is dropped.
    generation: u64,
}

impl Default for State {
    fn default() -> Self {
        State {
            page: Page::Period(Period::Today),
            receipt: None,
            scanner: Some(Scanner::new(clock::utc_offset())),
            scanned: None,
            generation: 0,
        }
    }
}

impl State {
    /// Read what the agents wrote since the last read, unless a read runs already or one was
    /// just done.
    fn scan(&mut self, cx: &mut Context<Island>) {
        if self.scanned.is_some_and(|at| at.elapsed() < RESCAN) {
            return;
        }
        let Some(mut scanner) = self.scanner.take() else {
            return;
        };
        let generation = self.generation;
        let (sender, receiver) = async_channel::bounded(1);
        let spawned = std::thread::Builder::new()
            .name("topsy-ai-stats".into())
            .spawn(move || {
                let started = Instant::now();
                let receipt = scanner.scan();
                log(&format!("ai stats read in {:?}", started.elapsed()));
                sender.send_blocking((scanner, receipt)).log_err();
            });
        if let Err(err) = spawned {
            eprintln!("topsy: no AI stats thread: {err}");
            self.scanner = Some(Scanner::new(clock::utc_offset()));
            return;
        }
        cx.spawn(async move |this, cx| {
            let Ok((scanner, receipt)) = receiver.recv().await else {
                return;
            };
            this.update(cx, |island, cx| {
                island.update_droplet(cx, |stats: &mut State, visible, cx| {
                    if stats.generation == generation {
                        stats.scanner = Some(scanner);
                        stats.scanned = Some(Instant::now());
                        stats.receipt = Some(receipt);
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

    /// The next side: the periods in turn, then the limits while Codex reports any.
    fn turn(&mut self) {
        let limits = self.receipt.as_ref().is_some_and(|r| !r.limits.is_empty());
        self.page = match self.page {
            Page::Period(Period::Month) if limits => Page::Limits,
            Page::Period(period) => Page::Period(period.next()),
            Page::Limits => Page::Period(Period::Today),
        };
    }

    fn draw(&self, cx: &mut Context<Island>) -> AnyElement {
        let paper = div()
            .id("ai-stats")
            .size_full()
            .flex()
            .flex_col()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                this.update_droplet(cx, |stats: &mut State, _, cx| {
                    stats.turn();
                    cx.notify();
                    None
                });
            }));
        let body = div()
            .flex_1()
            .min_h(px(0.0))
            .rounded_t(px(10.0))
            .bg(rgb(PAPER))
            .px(px(10.0))
            .pt(px(7.0))
            .flex()
            .flex_col()
            .font_family(MONO)
            .text_color(rgb(INK));
        let body = match (&self.receipt, self.page) {
            (None, _) => body.child(heading("Today")).child(rule()).child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .text_color(rgb(FADED))
                    .child("Reading transcripts…"),
            ),
            (Some(receipt), Page::Limits) => limits(body, &receipt.limits),
            (Some(receipt), Page::Period(period)) => summary(body, receipt, period),
        };
        paper.child(body).child(torn_edge()).into_any_element()
    }
}

impl Droplet for State {
    fn shown(&mut self, cx: &mut Context<Island>) {
        self.scan(cx);
    }

    fn switched_off(&mut self, _cx: &mut Context<Island>) {
        self.generation += 1;
        self.receipt = None;
        self.scanned = None;
        self.page = Page::Period(Period::Today);
        // A read that is still out is dropped when it comes home.
        self.scanner = Some(Scanner::new(clock::utc_offset()));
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
        self.draw(cx)
    }
}

/// The receipt's head: the sparkle, `AI RECEIPT` and the side showing.
fn heading(side: &str) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .text_size(px(9.5))
        .font_weight(FontWeight::BOLD)
        .child(icons::icon(Icon::Sparkles, 11.0, rgb(INK)))
        .child(div().flex_1().child("AI RECEIPT"))
        .child(div().text_color(rgb(FADED)).child(side.to_uppercase()))
}

fn line(label: &str, value: String) -> Div {
    div()
        .flex()
        .flex_row()
        .justify_between()
        .text_size(px(10.0))
        .line_height(px(13.0))
        .child(div().text_color(rgb(FADED)).child(label.to_owned()))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(value))
}

fn summary(body: Div, receipt: &Receipt, period: Period) -> Div {
    let figures = receipt.summary(period);
    let streak = match receipt.streak {
        1 => "1 DAY".to_string(),
        days => format!("{days} DAYS"),
    };
    body.child(heading(period.label()))
        .child(rule())
        .child(line("TIME", worked(figures.minutes)))
        .child(line("TOKENS", tokens(figures.tokens)))
        .child(line("API VALUE", dollars(figures.cost)))
        .child(rule())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(3.0))
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .child(icons::icon(
                    Icon::Fire,
                    11.0,
                    rgb(if receipt.streak > 0 { 0xff6b1a } else { FADED }),
                ))
                .child(div().flex_1().child("STREAK"))
                .child(streak),
        )
}

/// Codex's plan limits, each a bar of how much of its window is used.
fn limits(body: Div, limits: &[Limit]) -> Div {
    let bars = limits.iter().map(|limit| {
        let used = limit.used / 100.0;
        let colour = match limit.used {
            u if u >= 90.0 => 0xd70015,
            u if u >= 70.0 => 0xc93400,
            _ => INK,
        };
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(line(
                &format!("CODEX {}", limit.label().to_uppercase()),
                format!("{:.0}%", limit.used),
            ))
            .child(
                div()
                    .h(px(4.0))
                    .w_full()
                    .rounded_full()
                    .bg(rgba(0x1d1d1f1f))
                    .child(
                        div()
                            .h_full()
                            .w(px((WIDTH - 20.0) * used))
                            .rounded_full()
                            .bg(rgb(colour)),
                    ),
            )
    });
    body.child(heading("Limits"))
        .child(rule())
        .child(div().flex().flex_col().gap(px(5.0)).children(bars))
}

/// A dashed line across the receipt.
fn rule() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let width: f32 = bounds.size.width.into();
            let y = bounds.origin.y + bounds.size.height / 2.0;
            let mut x = 0.0;
            while x < width {
                let dash = size(px(3.0_f32.min(width - x)), px(1.0));
                window.paint_quad(fill(
                    Bounds::new(point(bounds.origin.x + px(x), y), dash),
                    rgba(0x1d1d1f59),
                ));
                x += 5.0;
            }
        },
    )
    .w_full()
    .h(px(7.0))
    .flex_shrink_0()
}

/// The receipt's torn bottom: a row of teeth in the paper's colour.
fn torn_edge() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let width: f32 = bounds.size.width.into();
            let origin = bounds.origin;
            let mut teeth = gpui::PathBuilder::fill();
            teeth.move_to(origin);
            let mut x = 0.0;
            while x < width {
                let mid = (x + TOOTH / 2.0).min(width);
                let end = (x + TOOTH).min(width);
                teeth.line_to(point(origin.x + px(mid), origin.y + px(EDGE)));
                teeth.line_to(point(origin.x + px(end), origin.y));
                x += TOOTH;
            }
            teeth.close();
            if let Ok(path) = teeth.build() {
                window.paint_path(path, rgb(PAPER));
            }
        },
    )
    .w_full()
    .h(px(EDGE))
    .flex_shrink_0()
}
