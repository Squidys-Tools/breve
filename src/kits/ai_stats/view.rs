//! The AI stats card's layout: a head with the page's name, the streak and where the page is
//! among the others, then the figures and the month's columns, or the limits' bars.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, Rgba, div, prelude::*, px,
    rgb, rgba,
};

use super::paint::{self, BAR_HEIGHT};
use super::{CLAUDE, CODEX, Page, State};
use crate::icons::{self, Icon};
use crate::{Island, kits::keep_press};
use model::ai_stats::{Limit, Period, Report, Tokens, dollars, resets_in, tokens, worked};

const DIM: u32 = 0xffffff80;
const FAINT: u32 = 0xffffff40;
const FIRE: u32 = 0xff8a3d;
const AMBER: u32 = 0xf4c15d;
const RED: u32 = 0xef6b5b;

fn colour(hex: u32) -> Rgba {
    rgba(hex << 8 | 0xff)
}

impl State {
    pub(super) fn draw(&self, cx: &mut Context<Island>) -> AnyElement {
        let card = div()
            .id("ai-stats")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .px(px(6.0))
            .pt(px(2.0))
            .pb(px(4.0))
            .text_color(rgb(0xffffff))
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
        let pages = self.pages();
        let page = self.page_number();
        match (&self.report, self.page) {
            (None, _) => card
                .child(head(Period::Today.label(), None, page, pages))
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
            (Some(report), Page::Limits) => card
                .child(head("Codex limits", None, page, pages))
                .child(limits(&report.limits, unix_now())),
            (Some(report), Page::Period(period)) => card
                .child(head(period.label(), Some(report.streak), page, pages))
                .child(summary(report, period)),
        }
        .into_any_element()
    }

    /// How many sides there are to turn through.
    fn pages(&self) -> usize {
        match self.report.as_ref().is_some_and(|r| !r.limits.is_empty()) {
            true => 4,
            false => 3,
        }
    }

    fn page_number(&self) -> usize {
        match self.page {
            Page::Period(Period::Today) => 0,
            Page::Period(Period::Week) => 1,
            Page::Period(Period::Month) => 2,
            Page::Limits => 3,
        }
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// The sparkle and the page's name, the streak if it has one, and a dot for each page.
fn head(title: &str, streak: Option<u32>, page: usize, pages: usize) -> Div {
    let dots = (0..pages).map(|index| {
        div()
            .size(px(4.0))
            .rounded_full()
            .bg(rgba(if index == page { 0xffffffff } else { FAINT }))
    });
    let streak = streak.map(|days| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .text_size(px(10.0))
            .font_weight(FontWeight::BOLD)
            .text_color(if days > 0 { colour(FIRE) } else { rgba(DIM) })
            .child(icons::icon(
                Icon::Fire,
                11.0,
                if days > 0 { colour(FIRE) } else { rgba(DIM) },
            ))
            .child(format!("{days}d"))
    });
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .h(px(14.0))
        .child(icons::icon(Icon::Sparkles, 11.0, rgb(0xffffff)))
        .child(
            div()
                .flex_1()
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgba(DIM))
                .child(title.to_uppercase()),
        )
        .children(streak)
        .child(div().flex().flex_row().gap(px(3.0)).children(dots))
}

/// A dot in an agent's colour and the tokens it used.
fn share(hex: u32, count: u64) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .child(div().size(px(5.0)).rounded_full().bg(colour(hex)))
        .child(tokens(count))
}

/// How long you worked, what it was worth and who used the tokens, over the month's columns.
fn summary(report: &Report, period: Period) -> Div {
    let figures = report.summary(period);
    let used: Tokens = figures.tokens;
    let split = div()
        .flex()
        .flex_row()
        .gap(px(6.0))
        .text_size(px(10.0))
        .text_color(rgba(DIM))
        .children((used.claude > 0).then(|| share(CLAUDE, used.claude)))
        .children((used.codex > 0).then(|| share(CODEX, used.codex)))
        .children((used.total() == 0).then(|| div().child("no tokens")));
    div()
        .flex_1()
        .flex()
        .flex_col()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_row()
                .items_end()
                .justify_between()
                .child(
                    div()
                        .text_size(px(22.0))
                        .line_height(px(24.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(worked(figures.minutes)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(dollars(figures.cost)),
                        )
                        .child(split),
                ),
        )
        .child(paint::history(
            report.daily.clone(),
            period.days() as usize,
        ))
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
        div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgba(DIM))
                            .child(limit.label().to_uppercase()),
                    )
                    .child(
                        div()
                            .text_size(px(17.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{:.0}%", left * 100.0)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(10.0))
                            .text_color(rgba(DIM))
                            .child("left"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(3.0))
                            .text_size(px(10.0))
                            .text_color(rgba(DIM))
                            .child(icons::icon(Icon::Rotate, 9.0, rgba(DIM)))
                            .child(resets_in(limit.resets_in(now))),
                    ),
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
