//! The system stats card, on the dark panel the AI stats card uses: the CPU's load over a
//! column graph on the left; memory and the home disk as bars, and the network's speed,
//! on the right; the uptime in the corner. It samples once a second only while it is drawn; the
//! rules are in `model::stats`, the readings in `os::sysinfo`.

use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, Div, FontWeight, MouseButton, Pixels, Window, canvas, div, point,
    prelude::*, px, rgba,
};

use super::panel::{AMBER, DIM, FAINT, Grid, RED, TEXT, label, opaque, panel, tint};
use super::{Card, Kit, keep_press};
use crate::Island;
use crate::booking::Booking;
use crate::icons::{self, Icon};
use crate::os::sysinfo;
use model::stats::{
    CAPACITY, Capacity, History, Rate, Stats, Strain, percent, speed, strain, uptime,
};

const WIDTH: f32 = 312.0;
/// The right column: memory, the disk and the network.
const METERS: f32 = 136.0;
const GRAPH: f32 = 42.0;
const BAR: f32 = 5.0;
const CPU: u32 = 0x8e8cff;
const MEMORY: u32 = 0x5ee6c8;
const DISK: u32 = 0x6aa8ff;
const DOWN: u32 = 0x6aa8ff;
const UP: u32 = 0xd08cff;

#[derive(Default)]
pub struct State {
    stats: Stats,
    /// The next sample.
    booked: Booking,
}

impl State {
    fn draw(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement {
        self.book(visible, cx);
        let stats = &self.stats;
        let meters = div()
            .w(px(METERS))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .justify_between()
            .child(meter("MEM", stats.memory(), MEMORY))
            .child(meter("DISK", stats.disk(), DISK))
            .child(network(stats.rate()));
        panel()
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .child(head(stats.uptime().map(uptime)))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .gap(px(14.0))
                    .child(processor(stats.cpu(), stats.cpu_history()))
                    .child(meters),
            )
            .into_any_element()
    }

    /// Book the next sample while the card is drawn; a folded notch books nothing.
    fn book(&self, visible: bool, cx: &mut Context<Island>) {
        if !visible {
            return;
        }
        let after = self.stats.next_sample(Instant::now());
        self.booked.book(after, cx, |island, cx| {
            island.update_kit(cx, |stats: &mut State, visible, cx| {
                stats.sample(visible, cx);
                None
            });
        });
    }

    fn sample(&mut self, visible: bool, cx: &mut Context<Island>) {
        if !visible {
            return;
        }
        self.stats.sample(sysinfo::reading(), Instant::now());
        cx.notify();
    }
}

impl Kit for State {
    fn card(&self) -> Option<&dyn Card> {
        Some(self)
    }
}

impl Card for State {
    fn width(&self) -> f32 {
        WIDTH
    }

    fn render(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement {
        self.draw(visible, cx)
    }
}

/// The chip and the card's name, and how long the machine has been up.
fn head(up: Option<String>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .h(px(12.0))
        .child(icons::icon(Icon::Cpu, 11.0, rgba(TEXT)))
        .child(label("SYSTEM").flex_1())
        .children(up.map(|up| {
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap(px(4.0))
                .child(label("UP"))
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(up),
                )
        }))
}

/// The CPU's load in large type over its last readings.
fn processor(load: Option<f32>, history: &History) -> Div {
    let figure = div()
        .flex()
        .flex_row()
        .items_baseline()
        .child(
            div()
                .text_size(px(20.0))
                .line_height(px(22.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(load.map_or_else(|| "–".to_string(), percent)),
        )
        .child(
            div()
                .ml(px(1.0))
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgba(DIM))
                .child("%"),
        )
        .child(div().flex_1())
        .child(label("CPU").text_color(rgba(opaque(CPU))));
    div()
        .flex_1()
        .flex()
        .flex_col()
        .justify_between()
        .child(figure)
        .child(graph(history))
}

/// A bar's colour: its own, then amber and red as it fills.
fn strained(load: f32, colour: u32) -> u32 {
    match strain(load) {
        Strain::Calm => colour,
        Strain::High => AMBER,
        Strain::Full => RED,
    }
}

/// Memory or the disk: its name and how much is used, over a bar of it.
fn meter(name: &'static str, capacity: Option<Capacity>, colour: u32) -> Div {
    let load = capacity.map_or(0.0, Capacity::load);
    let colour = strained(load, colour);
    div()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .justify_between()
                .child(label(name))
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::MEDIUM)
                        .whitespace_nowrap()
                        .child(capacity.map_or_else(|| "–".to_string(), Capacity::amount)),
                ),
        )
        .child(bar(load, colour))
}

/// The network's speed down and up.
fn network(rate: Option<Rate>) -> Div {
    let way = |up: bool, bytes: Option<f64>| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(3.0))
            .child(arrow(up))
            .child(bytes.map_or_else(|| "–".to_string(), speed))
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .text_size(px(10.0))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(label("NET").flex_1())
        .child(way(false, rate.map(|rate| rate.down)))
        .child(way(true, rate.map(|rate| rate.up)))
}

/// A small solid triangle pointing down for what comes in, up for what goes out.
fn arrow(up: bool) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let (left, top): (f32, f32) = (bounds.origin.x.into(), bounds.origin.y.into());
            let (width, height): (f32, f32) = (bounds.size.width.into(), bounds.size.height.into());
            let (tip, base) = match up {
                true => (top, top + height),
                false => (top + height, top),
            };
            let mut path = gpui::PathBuilder::fill();
            path.move_to(point(px(left), px(base)));
            path.line_to(point(px(left + width), px(base)));
            path.line_to(point(px(left + width / 2.0), px(tip)));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, rgba(opaque(if up { UP } else { DOWN })));
            }
        },
    )
    .w(px(6.0))
    .h(px(5.0))
    .flex_shrink_0()
}

/// What is in use as a solid fill over a dithered track.
fn bar(load: f32, colour: u32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let grid = Grid::new(window);
            let width: f32 = bounds.size.width.into();
            let (x, y): (f32, f32) = (bounds.origin.x.into(), bounds.origin.y.into());
            let reach = x + width * load.clamp(0.0, 1.0);
            grid.checker(window, (reach, x + width), (y, y + BAR), tint(colour, 0x59));
            grid.rect(window, (x, reach), (y, y + BAR), tint(colour, 0xff));
        },
    )
    .w_full()
    .h(px(BAR))
    .flex_shrink_0()
}

/// The CPU's history as columns, newest at the right: each a faint body under a solid cap, the
/// newest solid throughout. Columns this narrow are too thin to dither. Slots not yet sampled show as stubs, so the graph always spans its
/// time.
fn graph(history: &History) -> impl IntoElement {
    let values: Vec<f32> = history.values().collect();
    let ceiling = history.ceiling();
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let grid = Grid::new(window);
            let width: f32 = bounds.size.width.into();
            let (left, top): (f32, f32) = (bounds.origin.x.into(), bounds.origin.y.into());
            let floor = top + GRAPH;
            let pitch = width / CAPACITY as f32;
            let gap = (pitch * 0.3).clamp(1.0, 2.0);
            let empty = CAPACITY - values.len();
            for slot in 0..CAPACITY {
                let (from, to) = (
                    left + slot as f32 * pitch,
                    left + (slot + 1) as f32 * pitch - gap,
                );
                let Some(value) = slot.checked_sub(empty).and_then(|at| values.get(at)) else {
                    grid.rect(window, (from, to), (floor - 1.0, floor), rgba(FAINT).into());
                    continue;
                };
                let height = (value / ceiling).clamp(0.0, 1.0) * GRAPH;
                let peak = floor - height.max(2.0);
                if slot == CAPACITY - 1 {
                    grid.rect(window, (from, to), (peak, floor), tint(CPU, 0xff));
                    continue;
                }
                grid.rect(window, (from, to), (peak, floor), tint(CPU, 0x59));
                grid.rect(window, (from, to), (peak, peak + 2.0), tint(CPU, 0xff));
            }
        },
    )
    .w_full()
    .h(px(GRAPH))
    .flex_shrink_0()
}
