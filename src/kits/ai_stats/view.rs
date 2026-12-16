//! The AI stats card's layout, after T3 Code's usage page: a dark card with the side's name,
//! the streak, a chip for the period and a dot per side, then the period's cost or tokens, each
//! agent's share and the month's columns, or Codex's limits as bars with a pace tick and a reset
//! countdown.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, div, prelude::*, px, rgba,
};

use super::paint::{self, BAR_HEIGHT};
use super::{CLAUDE, CODEX, Face, State};
use crate::Island;
use crate::icons::{self, Icon};
use crate::kits::keep_press;
use crate::kits::panel::{AMBER, DIM, FAINT, RED, TEXT, label, opaque, panel};
use model::ai_stats::{Limit, Period, Report, Summary, Tool, dollars, resets_in, tokens, worked};

const CHIP: u32 = 0x000000bf;
const CHOSEN: u32 = 0xffffff24;
const FIRE: u32 = 0xff8a3dff;
const SAVED: u32 = 0x7fd69b;
/// The tokens by kind: read from the cache, fresh input (cache writes too), and output.
const CACHED: u32 = 0x6f6f6f;
const INPUT: u32 = 0xc9c9c9;
const OUTPUT: u32 = 0xf4c15d;

impl State {
    pub(super) fn draw(&self, cx: &mut Context<Island>) -> AnyElement {
        let card = panel()
            .id("ai-stats")
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                this.update_kit(cx, |stats: &mut State, _, cx| {
                    stats.turn();
                    cx.notify();
                    None
                });
            }));
        let dots = self.dots();
        let streak = self.report.as_ref().map(|report| report.streak);
        match (&self.report, self.face) {
            (None, Face::Cost | Face::Tokens | Face::Limits) => card
                .child(head("Cost", None, Some(self.period), dots, cx))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(10.0))
                        .text_color(rgba(DIM))
                        .child("Reading transcripts…"),
                ),
            (Some(report), Face::Limits) => card
                .child(head("Codex limits", None, None, dots, cx))
                .child(limits(&report.limits, unix_now())),
            (Some(report), Face::Cost) => card
                .child(head("Cost", streak, Some(self.period), dots, cx))
                .child(cost(report, self.period)),
            (Some(report), Face::Tokens) => card
                .child(head("Tokens", streak, Some(self.period), dots, cx))
                .child(used(report, self.period)),
        }
        .into_any_element()
    }

    /// A dot per side, the one showing lit.
    fn dots(&self) -> (usize, usize) {
        let pages = if self.has_limits() { 3 } else { 2 };
        let page = match self.face {
            Face::Cost => 0,
            Face::Tokens => 1,
            Face::Limits => 2,
        };
        (page, pages)
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// The sparkle and the side's name, the streak if it has one, the period's chip, and a dot for
/// each side.
fn head(
    title: &str,
    streak: Option<u32>,
    period: Option<Period>,
    (page, pages): (usize, usize),
    cx: &mut Context<Island>,
) -> Div {
    let dots = (0..pages).map(|index| {
        div()
            .size(px(4.0))
            .rounded_full()
            .bg(rgba(if index == page { TEXT } else { FAINT }))
    });
    let streak = streak.map(|days| {
        let colour = rgba(if days > 0 { FIRE } else { FAINT });
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .text_size(px(10.0))
            .font_weight(FontWeight::BOLD)
            .text_color(colour)
            .child(icons::icon(Icon::Fire, 11.0, colour))
            .child(format!("{days}d"))
    });
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .h(px(14.0))
        .child(icons::icon(Icon::Sparkles, 11.0, rgba(TEXT)))
        .child(label(title.to_uppercase()).flex_1())
        .children(streak)
        .children(period.map(|period| chip(period, cx)))
        .child(div().flex().flex_row().gap(px(3.0)).children(dots))
}

/// Today, 7d and 30d, the one counted lit; a click on one counts it.
fn chip(chosen: Period, cx: &mut Context<Island>) -> Div {
    let options = Period::ALL.into_iter().enumerate().map(|(index, period)| {
        div()
            .id(("ai-stats-period", index))
            .px(px(4.0))
            .rounded(px(4.0))
            .when(period == chosen, |option| {
                option.bg(rgba(CHOSEN)).text_color(rgba(TEXT))
            })
            .child(period.label())
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                this.update_kit(cx, |stats: &mut State, _, cx| {
                    if stats.period != period {
                        stats.period = period;
                        cx.notify();
                    }
                    None
                });
            }))
    });
    div()
        .flex()
        .flex_row()
        .p(px(1.0))
        .rounded(px(5.0))
        .bg(rgba(CHIP))
        .text_size(px(9.0))
        .line_height(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgba(DIM))
        .children(options)
}

/// The period's figure large, a line under it, and a row for each agent that worked: its share
/// of the figure and its own.
fn figures(big: String, under: String, rows: Vec<(u32, &'static str, f64, String)>) -> Div {
    let rows = rows.into_iter().map(|(hex, name, share, own)| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .child(div().size(px(6.0)).rounded_full().bg(rgba(opaque(hex))))
            .child(div().child(name))
            .child(
                div()
                    .w(px(26.0))
                    .flex()
                    .justify_end()
                    .text_color(rgba(DIM))
                    .child(format!("{:.0}%", share * 100.0)),
            )
            .child(
                div()
                    .min_w(px(40.0))
                    .flex()
                    .justify_end()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(own),
            )
    });
    div()
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(20.0))
                        .line_height(px(22.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(big),
                )
                .child(label(under)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .pt(px(2.0))
                .text_size(px(10.0))
                .children(rows),
        )
}

/// Each agent with tokens in the period, with its share of `measure` and that printed.
fn agents(
    figures: &Summary,
    measure: impl Fn(Tool) -> f64,
    print: impl Fn(f64) -> String,
) -> Vec<(u32, &'static str, f64, String)> {
    let total = measure(Tool::Claude) + measure(Tool::Codex);
    [
        (Tool::Claude, CLAUDE, "Claude"),
        (Tool::Codex, CODEX, "Codex"),
    ]
    .into_iter()
    .filter(|(tool, ..)| figures.agent(*tool).usage.total() > 0)
    .map(|(tool, hex, name)| {
        let own = measure(tool);
        let share = if total > 0.0 { own / total } else { 0.0 };
        (hex, name, share, print(own))
    })
    .collect()
}

/// The period's cost at API prices, each agent's, and the month's days by cost.
fn cost(report: &Report, period: Period) -> Div {
    let figures = report.summary(period);
    let sessions = figures.sessions();
    let under = format!(
        "API EST. · {sessions} SESSION{}",
        if sessions == 1 { "" } else { "S" }
    );
    let rows = agents(&figures, |tool| figures.agent(tool).cost, dollars);
    let days = (report.daily.iter())
        .map(|day| (day.claude_cost, day.codex_cost))
        .collect();
    div()
        .flex_1()
        .flex()
        .flex_col()
        .justify_between()
        .child(self::figures(dollars(figures.cost()), under, rows))
        .child(paint::history(days, period.days() as usize))
}

/// The period's tokens, each agent's, and the tokens by kind with what the cache saved.
fn used(report: &Report, period: Period) -> Div {
    let figures = report.summary(period);
    let under = format!("{} WORKED", worked(figures.minutes).to_uppercase());
    let rows = agents(
        &figures,
        |tool| figures.agent(tool).usage.total() as f64,
        |count| tokens(count as u64),
    );
    let usage = figures.usage();
    let kinds = [
        (usage.cache_read, CACHED, "Cache"),
        (usage.input + usage.cache_write(), INPUT, "In"),
        (usage.output, OUTPUT, "Out"),
    ];
    let legend = kinds.iter().map(|(count, hex, name)| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(3.0))
            .child(div().size(px(6.0)).rounded(px(1.5)).bg(rgba(opaque(*hex))))
            .child(div().text_color(rgba(DIM)).child(*name))
            .child(tokens(*count))
    });
    let saved = (figures.cache_savings >= 0.01).then(|| {
        div()
            .flex()
            .flex_row()
            .gap(px(3.0))
            .child(div().text_color(rgba(DIM)).child("saved"))
            .child(
                div()
                    .text_color(rgba(opaque(SAVED)))
                    .child(dollars(figures.cache_savings)),
            )
    });
    div()
        .flex_1()
        .flex()
        .flex_col()
        .justify_between()
        .child(self::figures(tokens(usage.total()), under, rows))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(paint::kinds(
                    kinds.iter().map(|(count, hex, _)| (*count, *hex)).collect(),
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .text_size(px(9.0))
                        .font_weight(FontWeight::MEDIUM)
                        .children(legend)
                        .child(div().flex_1())
                        .children(saved),
                ),
        )
}

/// Each of Codex's plan limits: how much is left, when it resets, and a bar for the window.
fn limits(limits: &[Limit], now: i64) -> Div {
    let rows = limits.iter().map(|limit| {
        let left = limit.left();
        let hue = match left {
            l if l <= 0.1 => RED,
            l if l <= 0.3 => AMBER,
            _ => CODEX,
        };
        let reset = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(3.0))
            .px(px(5.0))
            .py(px(1.0))
            .rounded(px(4.0))
            .bg(rgba(CHIP))
            .text_size(px(9.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(icons::icon(Icon::Rotate, 9.0, rgba(DIM)))
            .child(resets_in(limit.resets_in(now)));
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .child(label(limit.label().to_uppercase()).w(px(30.0)))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .gap(px(3.0))
                            .flex_1()
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .line_height(px(17.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgba(if hue == CODEX { TEXT } else { opaque(hue) }))
                                    .child(format!("{:.0}%", left * 100.0)),
                            )
                            .child(label("left")),
                    )
                    .child(reset),
            )
            .child(
                div()
                    .h(px(BAR_HEIGHT))
                    .child(paint::bar(left, limit.time_left(now), hue)),
            )
    });
    div()
        .flex_1()
        .flex()
        .flex_col()
        .justify_evenly()
        .children(rows)
}
