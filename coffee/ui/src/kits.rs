//! The Kits page: every kit that is on, as a tile in a strip that turns a page at a time.

use breve_core::kits::{Act as On, GAP as TILE_GAP, Kit, PAD, TILE};
use breve_core::{Act, App};
use coffee::*;
use model::calendar::week_from;
use model::focus::{Clock, Phase, clock};
use model::stats::{CAPACITY, Capacity, History, Strain, network_ceiling, percent, speed, strain};
use model::weather::{Condition, Forecast, Show};

use crate::notch::{NotchView, does};
use crate::style::*;
use crate::{Icon, icon};

/// How far a tile rises as it comes in.
const RISE: f32 = 18.0;

pub fn kits(app: &App) -> Node {
    let kits = &app.kits;
    let layout = kits.layout();
    if layout.tiles.is_empty() {
        return col()
            .size_full()
            .items_center()
            .justify_center()
            .gap(8)
            .child(icon(Icon::Kits, 24.0, DIM))
            .child(text("No kits yet").size(13).color(rgba(0xffffff99)));
    }
    let stride = layout.wide + 2.0 * PAD;
    let count = layout.tiles.len();
    let leaves = layout.pages.iter().enumerate().map(|(at, page)| {
        let columns = page.clone().map(|column| {
            let wide = layout.widths[column];
            let tiles = layout.columns[column].clone().map(|index| {
                let come = kits.entrance(index, count);
                row()
                    .w(wide)
                    .h(TILE)
                    .justify_center()
                    .offset(0, (1.0 - come) * RISE)
                    .opacity(come.min(1.0))
                    .child(tile(app, layout.tiles[index]))
            });
            col().gap(TILE_GAP).children(tiles)
        });
        row()
            .absolute()
            .left((at as f32 - kits.along()) * stride)
            .w(stride)
            .p(PAD)
            .gap(TILE_GAP)
            .justify_center()
            .children(columns)
    });
    let pages = layout.pages.len();
    stack()
        .key("kits")
        .size_full()
        .children(leaves)
        .child((pages > 1).then(|| {
            let turn = |this: &mut NotchView, at, cx: &mut Cx| this.act(Act::Kit(On::Page(at)), cx);
            dots("kits-page", pages, kits.page(), turn)
                .absolute()
                .bottom(3)
                .center_x()
        }))
        .on_wheel(|this: &mut NotchView, e, cx| {
            let (dx, dy, notch) = (e.delta.x, e.delta.y, !e.precise);
            this.act(Act::Kit(On::Scroll { dx, dy, notch }), cx);
        })
}

fn tile(app: &App, kit: Kit) -> Node {
    let inside = match kit {
        Kit::Calendar => calendar(app),
        Kit::Focus => focus(app),
        Kit::Stats => stats(app),
        Kit::Weather => weather(app),
    };
    inside.w(kit.width()).h(TILE)
}

fn on(act: On) -> impl Fn(&mut NotchView, &Event, &mut Cx) + 'static {
    does(Act::Kit(act))
}

/// Today and its week over the month, which the chevrons browse.
fn calendar(app: &App) -> Node {
    const HEAD: f32 = 15.0;
    const INITIALS: f32 = 11.0;
    const WEEK: f32 = (TILE - HEAD - INITIALS) / 6.0;
    let kits = &app.kits;
    let (today, this_month) = (kits.today, kits.today.year_month());
    let shown = kits.browse.shown(this_month);
    let away = shown != this_month;
    let month = match shown.year == today.year {
        true => shown.short().to_owned(),
        false => format!("{} {}", shown.short(), shown.year),
    };
    let bold = |value: String, color| text(value).size(11).weight(700).color(color);
    let chevron = |glyph, months, name: &str| {
        row()
            .w(HEAD)
            .h(HEAD)
            .rounded(4)
            .items_center()
            .justify_center()
            .cursor(Cursor::Pointer)
            .hover(|n| n.bg(FACE))
            .label(name)
            .child(icon(glyph, 10.0, DIM))
            .on_click(on(On::Browse(months)))
    };
    let head = row()
        .h(HEAD)
        .items_center()
        .justify_between()
        .child(
            row()
                .gap(4)
                .items_center()
                .child(bold(today.weekday().short().into(), RED))
                .child(bold(today.day.to_string(), INK))
                .child(
                    text(format!("W{}", today.iso_week().1))
                        .size(SMALL)
                        .color(DIM),
                )
                .on_click(on(On::ThisMonth)),
        )
        .child(
            row()
                .items_center()
                .child(chevron(Icon::ChevronLeft, -1, "Month before"))
                .child(bold(month, if away { INK } else { RED }))
                .child(chevron(Icon::ChevronRight, 1, "Month after")),
        );
    let week = week_from(kits.first_day);
    let cell = |height| row().grow().h(height).items_center().justify_center();
    let initials = row().h(INITIALS).children(week.map(|day| {
        let color = if day.is_weekend() { FAINT } else { DIM };
        cell(INITIALS).child(text(day.initial()).size(8.5).weight(600).color(color))
    }));
    let weeks = shown.grid(kits.first_day).into_iter().map(|days| {
        row()
            .h(WEEK)
            .children(days.into_iter().zip(week).map(|(day, weekday)| {
                let Some(day) = day else {
                    return cell(WEEK);
                };
                let now = !away && day == today.day;
                let color = if weekday.is_weekend() && !now {
                    DIM
                } else {
                    INK
                };
                cell(WEEK)
                    .child(now.then(|| {
                        row()
                            .absolute()
                            .center_x()
                            .center_y()
                            .w(13)
                            .h(13)
                            .rounded_full()
                            .bg(RED)
                    }))
                    .child(text(day).size(9.5).weight(600).color(color))
            }))
    });
    col().child(head).child(initials).children(weeks)
}

/// A focus and break timer.
fn focus(app: &App) -> Node {
    let timer = &app.kits.focus;
    let idle = timer.clock() == Clock::Idle;
    let running = matches!(timer.clock(), Clock::Running { .. });
    let tab = |phase, name: &str| {
        let up = timer.phase() == phase;
        row()
            .key(format!("phase-{name}"))
            .px(10)
            .py(3)
            .rounded_full()
            .cursor(Cursor::Pointer)
            .bg(if up {
                ORANGE.alpha(0.2)
            } else {
                Color::TRANSPARENT
            })
            .transition(Spring::SNAPPY)
            .child(
                text(name)
                    .size(11)
                    .weight(600)
                    .color(if up { ORANGE } else { DIM }),
            )
            .on_click(on(On::Phase(phase)))
    };
    let step = |glyph, steps, name: &str| {
        let can = timer.can_adjust(steps);
        let button = round(glyph, 22.0, 12.0, INK)
            .label(name)
            .opacity(match (idle, can) {
                (false, _) => 0.0,
                (true, true) => 1.0,
                (true, false) => 0.3,
            });
        if can {
            button.on_click(on(On::Minutes(steps)))
        } else {
            button
        }
    };
    let play = if running { Icon::Pause } else { Icon::Play };
    col()
        .justify_between()
        .items_center()
        .py(2)
        .child(
            row()
                .p(2)
                .rounded_full()
                .bg(rgba(0xffffff14))
                .child(tab(Phase::Focus, "Focus"))
                .child(tab(Phase::Break, "Break")),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(step(Icon::Minus, -1, "Five minutes less"))
                .child(
                    text(clock(timer.remaining(app.now())))
                        .size(LARGE)
                        .weight(600)
                        .font(Font::TABULAR)
                        .color(ORANGE),
                )
                .child(step(Icon::Add, 1, "Five minutes more")),
        )
        .child(
            row()
                .gap(12)
                .child(
                    round(play, 30.0, 15.0, Color::BLACK)
                        .bg(ORANGE)
                        .hover(|n| n.bg(rgb(0xffb340)))
                        .label(if running { "Pause" } else { "Start" })
                        .on_click(on(On::PlayPause)),
                )
                .child(
                    round(Icon::Reset, 30.0, 15.0, INK)
                        .label("Reset")
                        .on_click(on(On::Reset)),
                ),
        )
}

const CPU: Color = rgb(0x8e8cff);
const MEMORY: Color = rgb(0x5ee6c8);
const DISK: Color = rgb(0x6aa8ff);
const UP: Color = rgb(0xd08cff);
const TRACK: f32 = 160.0;
const STAT: f32 = 20.0;

/// How the machine is doing: memory, disk, processor and network.
fn stats(app: &App) -> Node {
    let stats = &app.kits.stats;
    let (down, up) = stats.network_history();
    let ceiling = network_ceiling(down, up);
    let split = |value: String| match value.split_once(' ') {
        Some((number, unit)) => (number.to_owned(), format!(" {unit}")),
        None => (value, String::new()),
    };
    let amount = |capacity: Option<Capacity>| capacity.map(|capacity| split(capacity.amount()));
    let load = stats.cpu().map(|load| (percent(load), "%".to_owned()));
    let rate = stats.rate().map(|rate| split(speed(rate.down)));
    let processor = vec![(stats.cpu_history().clone(), CPU, 1.5)];
    let network = vec![(up.clone(), UP, 1.0), (down.clone(), DISK, 1.5)];
    col()
        .justify_between()
        .py(3)
        .child(stat(
            "MEM",
            MEMORY,
            filled(stats.memory(), MEMORY),
            amount(stats.memory()),
        ))
        .child(stat(
            "DISK",
            DISK,
            filled(stats.disk(), DISK),
            amount(stats.disk()),
        ))
        .child(stat(
            "CPU",
            CPU,
            graph(processor, stats.cpu_history().ceiling()),
            load,
        ))
        .child(stat("NET", DISK, graph(network, ceiling), rate))
}

fn stat(name: &str, color: Color, track: Node, figure: Option<(String, String)>) -> Node {
    let (number, unit) = figure.unwrap_or_else(|| ("–".into(), String::new()));
    row()
        .h(STAT)
        .items_center()
        .gap(10)
        .child(text(name).size(SMALL).weight(700).color(color).w(32))
        .child(track)
        .child(
            row()
                .grow()
                .justify_end()
                .items_center()
                .child(text(number).size(13).weight(600).font(Font::TABULAR))
                .child(text(unit).size(11).weight(600).color(DIM)),
        )
}

fn filled(capacity: Option<Capacity>, color: Color) -> Node {
    const CELLS: usize = 20;
    let load = capacity.map_or(0.0, Capacity::load).clamp(0.0, 1.0);
    let lit = (load * CELLS as f32).round() as usize;
    let color = match strain(load) {
        Strain::Calm => color,
        Strain::High => ORANGE,
        Strain::Full => RED,
    };
    row().w(TRACK).h(8).gap(2).children((0..CELLS).map(|cell| {
        row()
            .grow()
            .h_full()
            .rounded(1.5)
            .bg(if cell < lit { color } else { color.alpha(0.16) })
    }))
}

fn graph(lines: Vec<(History, Color, f32)>, ceiling: f32) -> Node {
    canvas(move |c, bounds| {
        for (history, color, width) in &lines {
            let values: Vec<f32> = history.values().collect();
            if values.len() < 2 {
                continue;
            }
            let step = bounds.w / (CAPACITY - 1) as f32;
            let start = bounds.x + bounds.w - step * (values.len() - 1) as f32;
            let at = |(index, value): (usize, &f32)| {
                let level = (value / ceiling.max(f32::EPSILON)).clamp(0.0, 1.0);
                let y = bounds.y + width + (bounds.h - 2.0 * width) * (1.0 - level);
                pt(start + step * index as f32, y)
            };
            let points: Vec<Point> = values.iter().enumerate().map(at).collect();
            let (first, last) = (points[0], points[points.len() - 1]);
            let mut area = Path::new();
            area.move_to(pt(first.x, bounds.y + bounds.h));
            for point in &points {
                area.line_to(*point);
            }
            area.line_to(pt(last.x, bounds.y + bounds.h)).close();
            let fade = [(0.0, color.alpha(0.25)), (1.0, color.alpha(0.0))];
            c.fill_gradient(&area, &Gradient::linear(180.0, &fade));
            c.round_polyline(&points, *width, *color);
            c.circle(last, 2.2, *color);
        }
    })
    .w(TRACK)
    .h(STAT)
}

fn sky(condition: Condition, is_day: bool) -> Icon {
    match (condition, is_day) {
        (Condition::Clear, true) => Icon::Sun,
        (Condition::Clear, false) => Icon::Moon,
        (Condition::PartlyCloudy, true) => Icon::SunCloud,
        (Condition::PartlyCloudy, false) => Icon::MoonCloud,
        (Condition::Cloudy, _) => Icon::Cloud,
        (Condition::Fog, _) => Icon::Fog,
        (Condition::Drizzle, _) => Icon::Drizzle,
        (Condition::Rain, _) => Icon::Rain,
        (Condition::Snow, _) => Icon::Snow,
        (Condition::Thunder, _) => Icon::Thunder,
    }
}

/// The weather where you are, now and in the next hours.
fn weather(app: &App) -> Node {
    let show = app.kits.weather.show();
    let day = !matches!(show, Show::Forecast(Forecast { is_day: false, .. }));
    let colors = match day {
        true => [(0.0, rgb(0x4a90d9)), (1.0, rgb(0x6aa8e8))],
        false => [(0.0, rgb(0x1c2a4a)), (1.0, rgb(0x2c3e66))],
    };
    let small = |value: String| text(value).size(SMALL).weight(600);
    let place = row()
        .items_center()
        .gap(3)
        .child(text("My location").size(11).weight(600))
        .child(icon(Icon::Location, 10.0, INK));
    let card = col()
        .p(10)
        .rounded(16)
        .bg_gradient(Gradient::linear(180.0, &colors));
    let forecast = match show {
        Show::Forecast(forecast) => forecast,
        Show::Loading => return card.child(place).child(words("Loading…").mt(20)),
        Show::LocationOff => return card.child(place).child(words("Location is off").mt(20)),
        Show::Unavailable => return card.child(place).child(words("No weather").mt(20)),
    };
    let now = col().child(place).child(
        text(format!("{}°", forecast.temperature))
            .size(LARGE)
            .weight(300)
            .line_height(1.1),
    );
    let about = col()
        .items_end()
        .gap(1)
        .child(icon(sky(forecast.condition, forecast.is_day), 14.0, INK))
        .child(small(forecast.condition.label(forecast.is_day).into()))
        .child(small(format!("H:{}° L:{}°", forecast.high, forecast.low)));
    let hours = forecast.hours.iter().map(|hour| {
        col()
            .items_center()
            .gap(1)
            .child(text(hour.hour).size(9).weight(600).color(rgba(0xffffffb3)))
            .child(icon(sky(hour.condition, hour.is_day), 13.0, INK))
            .child(small(format!("{}°", hour.temperature)))
    });
    card.justify_between()
        .child(row().justify_between().child(now).child(about))
        .child(row().justify_between().px(2).children(hours))
}
