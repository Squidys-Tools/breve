//! The system stats card: a row each for memory, the home disk, the CPU and the network, drawn
//! straight on the notch with no panel behind them. Memory and the disk are lit segments, the CPU
//! and the network lines that fade in from the left. It samples once a second only while it is
//! drawn; the rules are in `model::stats`, the readings in `os::sysinfo`.

use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, Div, FontWeight, MouseButton, Pixels, Point, Window, canvas, div,
    fill, linear_color_stop, linear_gradient, point, prelude::*, px, rgba, size,
};

use super::panel::{AMBER, DIM, RED, label, opaque, tint};
use super::{Card, Kit, keep_press};
use crate::Island;
use crate::booking::Booking;
use crate::os::sysinfo;
use model::stats::{
    CAPACITY, Capacity, History, Stats, Strain, network_ceiling, percent, speed, strain,
};

const WIDTH: f32 = 312.0;
/// Every row's meter or graph, so they line up down the card.
const TRACK: f32 = 160.0;
const ROW: f32 = 20.0;
const SEGMENTS: usize = 20;
const SEGMENT_HEIGHT: f32 = 8.0;
const SEGMENT_GAP: f32 = 2.0;
/// How far in from the left a graph's line takes to reach full strength.
const FADE: f32 = 0.35;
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
        let (down, up) = stats.network_history();
        let ceiling = network_ceiling(down, up);
        let memory = capacity_row("MEM", MEMORY, stats.memory());
        let disk = capacity_row("DISK", DISK, stats.disk());
        let cpu = row(
            "CPU",
            CPU,
            graph(vec![(stats.cpu_history().clone(), CPU, 1.5)], {
                stats.cpu_history().ceiling()
            }),
            figure(stats.cpu().map(|load| (percent(load), "%".to_string()))),
        );
        let network = row(
            "NET",
            DOWN,
            graph(
                vec![(up.clone(), UP, 1.0), (down.clone(), DOWN, 1.5)],
                ceiling,
            ),
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(arrow())
                .child(figure(stats.rate().map(|rate| {
                    let text = speed(rate.down);
                    match text.split_once(' ') {
                        Some((number, unit)) => (number.to_string(), format!(" {unit}")),
                        None => (text, String::new()),
                    }
                }))),
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .py(px(3.0))
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .child(memory)
            .child(disk)
            .child(cpu)
            .child(network)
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

/// The name in its colour, the meter or graph, and the reading at the right edge.
fn row(name: &'static str, colour: u32, track: impl IntoElement, reading: impl IntoElement) -> Div {
    div()
        .h(px(ROW))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(label(name).w(px(32.0)).text_color(rgba(opaque(colour))))
        .child(track)
        .child(
            div()
                .flex_1()
                .flex()
                .flex_row()
                .justify_end()
                .child(reading),
        )
}

/// A figure in large type and its unit dimmed after it; a dash before the first reading.
fn figure(parts: Option<(String, String)>) -> Div {
    let (number, unit) = parts.unwrap_or_else(|| ("–".to_string(), String::new()));
    div()
        .flex()
        .flex_row()
        .items_baseline()
        .whitespace_nowrap()
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().text_size(px(13.0)).child(number))
        .child(div().text_size(px(11.0)).text_color(rgba(DIM)).child(unit))
}

/// Memory or the disk: lit segments for what is used, amber then red as it fills.
fn capacity_row(name: &'static str, colour: u32, capacity: Option<Capacity>) -> Div {
    let load = capacity.map_or(0.0, Capacity::load);
    let lit = match strain(load) {
        Strain::Calm => colour,
        Strain::High => AMBER,
        Strain::Full => RED,
    };
    let amount = capacity.map(|capacity| {
        let text = capacity.amount();
        match text.split_once(' ') {
            Some((used, rest)) => (used.to_string(), format!(" {rest}")),
            None => (text, String::new()),
        }
    });
    row(name, colour, segments(load, lit), figure(amount))
}

fn segments(load: f32, colour: u32) -> impl IntoElement {
    let lit = (load.clamp(0.0, 1.0) * SEGMENTS as f32).round() as usize;
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let width = (TRACK - SEGMENT_GAP * (SEGMENTS - 1) as f32) / SEGMENTS as f32;
            for index in 0..SEGMENTS {
                let at = bounds.origin + point(px(index as f32 * (width + SEGMENT_GAP)), px(0.0));
                let alpha = if index < lit { 0xff } else { 0x29 };
                let cell = Bounds::new(at, size(px(width), px(SEGMENT_HEIGHT)));
                window.paint_quad(fill(cell, tint(colour, alpha)).corner_radii(px(1.5)));
            }
        },
    )
    .w(px(TRACK))
    .h(px(SEGMENT_HEIGHT))
    .flex_shrink_0()
}

/// A small solid triangle pointing down: the figure is the download speed.
fn arrow() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let origin = bounds.origin;
            let (width, height) = (bounds.size.width, bounds.size.height);
            let mut path = gpui::PathBuilder::fill();
            path.move_to(origin);
            path.line_to(origin + point(width, px(0.0)));
            path.line_to(origin + point(width / 2.0, height));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, rgba(opaque(DOWN)));
            }
        },
    )
    .w(px(7.0))
    .h(px(6.0))
    .flex_shrink_0()
}

/// Histories as lines over a fading fill, newest at the right edge, each with its width; the
/// lines share `ceiling`, so the later ones draw over the earlier.
fn graph(lines: Vec<(History, u32, f32)>, ceiling: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            for (history, colour, width) in &lines {
                let values: Vec<f32> = history.values().collect();
                paint_line(bounds, &values, ceiling, (*colour, *width), window);
            }
        },
    )
    .w(px(TRACK))
    .h(px(ROW))
    .flex_shrink_0()
}

fn paint_line(
    bounds: Bounds<Pixels>,
    values: &[f32],
    ceiling: f32,
    (colour, line): (u32, f32),
    window: &mut Window,
) {
    if values.len() < 2 {
        return;
    }
    let origin = bounds.origin;
    let width: f32 = bounds.size.width.into();
    let height: f32 = bounds.size.height.into();
    let step = width / (CAPACITY - 1) as f32;
    let start = width - step * (values.len() - 1) as f32;
    let points: Vec<Point<Pixels>> = (values.iter().enumerate())
        .map(|(index, value)| {
            let level = (value / ceiling.max(f32::EPSILON)).clamp(0.0, 1.0);
            let y = line + (height - 2.0 * line) * (1.0 - level);
            origin + point(px(start + step * index as f32), px(y))
        })
        .collect();
    let bottom = origin.y + px(height);
    let mut area = gpui::PathBuilder::fill();
    area.move_to(point(points[0].x, bottom));
    for corner in &points {
        area.line_to(*corner);
    }
    area.line_to(point(points[points.len() - 1].x, bottom));
    area.close();
    if let Ok(path) = area.build() {
        let fade = linear_gradient(
            180.0,
            linear_color_stop(tint(colour, 0x40), 0.0),
            linear_color_stop(tint(colour, 0x00), 1.0),
        );
        window.paint_path(path, fade);
    }
    // One stroke per segment, so the line can fade in from the left edge.
    for pair in points.windows(2) {
        let from: f32 = (pair[0].x - origin.x).into();
        let strength = (from / (width * FADE)).clamp(0.15, 1.0);
        let mut stroke = gpui::PathBuilder::stroke(px(line));
        stroke.move_to(pair[0]);
        stroke.line_to(pair[1]);
        if let Ok(path) = stroke.build() {
            window.paint_path(path, tint(colour, (strength * 255.0) as u8));
        }
    }
    let end = points[points.len() - 1];
    let dot = 2.2;
    let cap = Bounds::new(
        end - point(px(dot), px(dot)),
        size(px(2.0 * dot), px(2.0 * dot)),
    );
    window.paint_quad(fill(cap, rgba(opaque(colour))).corner_radii(px(dot)));
}
