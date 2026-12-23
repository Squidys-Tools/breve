//! How a glance looks in the notch: an icon, its name, and on the right what it's at. Two
//! share the notch side by side, unless a headset's card has it to itself. A finished download
//! shows itself in Explorer when clicked, a running zip is cancelled, and a notification opens its
//! app.

use std::time::{Duration, Instant};

use gpui::{AnyElement, ClickEvent, Context, Div, Rgba, Window, div, prelude::*, px, rgb, rgba};

use super::State;
use super::card::{self, Picture};
use crate::Island;
use crate::frame::PEEK;
use crate::headset::art::Turn;
use crate::hud::{GREEN, RED, cell};
use crate::icons::{self, Icon};
use crate::os::notifications;
use model::archive::Verb;
use model::focus::{self, Phase};
use model::glance::{Countdown, Glance, Glances, Key};
use model::headset::spin;
use model::headset::{Form, Power};
use model::stay_awake;
use model::transform::size;

const ONE: f32 = 280.0;
const TWO: f32 = 440.0;
pub(super) const DIM: u32 = 0xffffff99;
const ORANGE: u32 = 0xff9f0a;
const BLUE: u32 = 0x0a84ff;

impl State {
    /// The peek's size while it shows glances.
    pub(crate) fn size(&self) -> Option<(f32, f32)> {
        size_of(&self.list)
    }

    /// The glances in the dropped notch, if any are on. A peek opened to look shows them too.
    pub(crate) fn peek(
        &self,
        scale: f32,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> Option<Div> {
        let glances = self.on_screen();
        if let Some((_, Glance::Connected { name, form, power })) = glances.card() {
            let size = (card::ART * scale).round() as u32;
            let picture = match self
                .art
                .frames(*form, size, cx, |island| &island.glance.art)
            {
                Turn::Ready(frames) => {
                    // The spin starts once it is drawn.
                    let since = self.card_since.get().unwrap_or_else(Instant::now);
                    self.card_since.set(Some(since));
                    let (frame, turning) = spin::frame_at(since.elapsed());
                    if turning {
                        // Each of the display's frames, for the spin's moment only: a timer is held to
                        // Windows' 15.6 ms tick, and would wait two.
                        window.request_animation_frame();
                    }
                    // Still drawing past where the spin has got to: hold the last frame in.
                    (frames.get(frame).or(frames.last()))
                        .cloned()
                        .map_or(Picture::Glyph, Picture::Frame)
                }
                Turn::Failed => Picture::Glyph,
                Turn::Drawing => Picture::Drawing,
            };
            return Some(card::card(name, *form, *power, picture));
        }
        let (w, h) = size_of(glances)?;
        let now = Instant::now();
        let ends = (glances.shown()).filter_map(|(_, glance)| match glance {
            Glance::Countdown { ends, .. } => *ends,
            Glance::Downloading { .. }
            | Glance::Downloaded { .. }
            | Glance::Connected { .. }
            | Glance::Disconnected { .. }
            | Glance::PhaseOver { .. }
            | Glance::Archiving { .. }
            | Glance::ArchiveFailed { .. }
            | Glance::Notified { .. }
            | Glance::TextCopied { .. }
            | Glance::NoText { .. }
            | Glance::Ended(_) => None,
        });
        if let Some(after) = ends.filter_map(|ends| next_second(ends, now)).min() {
            self.ticking.book(after, cx, |_, cx| cx.notify());
        }
        Some(
            div()
                .w(px(w))
                .h(px(h))
                .flex_shrink_0()
                .px(px(14.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .text_xs()
                .children(glances.shown().enumerate().flat_map(|(i, (key, a))| {
                    let divider =
                        (i > 0).then(|| div().w(px(1.0)).h(px(14.0)).bg(rgba(0xffffff2e)));
                    divider
                        .map(IntoElement::into_any_element)
                        .into_iter()
                        .chain([clickable(row(a, now), key, a, cx)])
                })),
        )
    }
}

fn size_of(glances: &Glances) -> Option<(f32, f32)> {
    if let Some((_, Glance::Connected { .. })) = glances.card() {
        return Some(card::SIZE);
    }
    match glances.shown().count() {
        0 => None,
        1 => Some((ONE, PEEK.1)),
        _ => Some((TWO, PEEK.1)),
    }
}

fn clickable(row: Div, key: &Key, glance: &Glance, cx: &mut Context<Island>) -> AnyElement {
    let id = match key {
        Key::Download(id) | Key::Archive(id) => *id,
        Key::Notification => return notification(row, glance),
        Key::Device(_) | Key::Timer | Key::Text | Key::Countdown(_) => {
            return row.into_any_element();
        }
    };
    match glance {
        Glance::Downloaded { path, .. } => {
            let (key, path) = (key.clone(), path.clone());
            row.id(("download", id as usize))
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    cx.stop_propagation();
                    this.update_glances(cx, |glance| {
                        Some(glance.show_download(&key, path.clone()))
                    });
                }))
                .into_any_element()
        }
        Glance::Archiving { .. } => row
            .id(("archive", id as usize))
            .on_click(move |_: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                crate::archive::job::cancel(id);
            })
            .into_any_element(),
        Glance::Downloading { .. }
        | Glance::Connected { .. }
        | Glance::Disconnected { .. }
        | Glance::PhaseOver { .. }
        | Glance::ArchiveFailed { .. }
        | Glance::Notified { .. }
        | Glance::TextCopied { .. }
        | Glance::NoText { .. }
        | Glance::Countdown { .. }
        | Glance::Ended(_) => row.into_any_element(),
    }
}

/// How long until a countdown ending at `ends` reads a new second; none once it has ended.
fn next_second(ends: Instant, now: Instant) -> Option<Duration> {
    let left = ends.saturating_duration_since(now);
    if left.is_zero() {
        return None;
    }
    let into = Duration::from_nanos(u64::from(left.subsec_nanos()));
    Some(if into.is_zero() {
        Duration::from_secs(1)
    } else {
        into
    })
}

fn notification(row: Div, glance: &Glance) -> AnyElement {
    let Glance::Notified { app_id, .. } = glance else {
        return row.into_any_element();
    };
    let app_id = app_id.clone();
    row.id("notification")
        .cursor_pointer()
        .on_click(move |_: &ClickEvent, _window, cx| {
            cx.stop_propagation();
            notifications::open_app(app_id.clone());
        })
        .into_any_element()
}

fn row(glance: &Glance, now: Instant) -> Div {
    let (glyph, color, name, trailing) = parts(glance, now);
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(icons::icon(glyph, 16.0, color).flex_shrink_0())
        .child(div().flex_1().min_w(px(0.0)).truncate().child(name))
        .child(trailing.flex_shrink_0())
}

/// A row's icon, its colour, its name, and what it's at on the right.
fn parts(glance: &Glance, now: Instant) -> (Icon, Rgba, String, Div) {
    let (glyph, color, name, trailing) = match glance {
        Glance::Downloading { name, bytes } => (
            Icon::Download,
            rgb(0xffffff),
            name.as_str(),
            div().text_color(rgba(DIM)).child(size(*bytes)),
        ),
        Glance::Downloaded { name, .. } => (
            Icon::Tick,
            rgb(GREEN),
            name.as_str(),
            div().text_color(rgba(DIM)).child("Done"),
        ),
        Glance::Connected { name, form, power } => (
            glyph(*form),
            rgb(0xffffff),
            name.as_str(),
            match power.and_then(Power::lowest) {
                Some(p) => div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().text_color(rgba(DIM)).child(format!("{p}%")))
                    .child(cell(p, if p <= 20 { RED } else { GREEN })),
                None => div().text_color(rgba(DIM)).child("Connected"),
            },
        ),
        Glance::Disconnected { name, form } => (
            glyph(*form),
            rgba(DIM),
            name.as_str(),
            div().text_color(rgba(DIM)).child("Disconnected"),
        ),
        Glance::Archiving {
            verb,
            name,
            percent,
        } => (
            archive_glyph(*verb),
            rgb(0xffffff),
            name.as_str(),
            div().text_color(rgba(DIM)).child(format!("{percent}%")),
        ),
        Glance::ArchiveFailed { verb, name } => (
            archive_glyph(*verb),
            rgb(RED),
            name.as_str(),
            div().text_color(rgb(RED)).child(verb.failure()),
        ),
        Glance::Notified { app, title, .. } => (
            Icon::Bell,
            rgb(BLUE),
            title.as_str(),
            div().text_color(rgba(DIM)).child(app.clone()),
        ),
        Glance::TextCopied { line } => (
            Icon::CopyText,
            rgb(GREEN),
            line.as_str(),
            div().text_color(rgba(DIM)).child("Copied"),
        ),
        Glance::NoText { why } => (Icon::CopyText, rgb(RED), why.as_str(), div()),
        Glance::Countdown { what, ends } => {
            let left = ends.map(|ends| ends.saturating_duration_since(now));
            let (glyph, color, name, clock) = match what {
                Countdown::Focus => (Icon::Timer, rgb(ORANGE), "Focus", left.map(focus::clock)),
                Countdown::Break => (Icon::Timer, rgb(GREEN), "Break", left.map(focus::clock)),
                Countdown::Awake => (
                    Icon::Coffee,
                    rgb(ORANGE),
                    "Awake",
                    left.map(stay_awake::clock),
                ),
            };
            let clock = clock.unwrap_or_else(|| "On".into());
            (glyph, color, name, div().text_color(rgba(DIM)).child(clock))
        }
        Glance::PhaseOver { ended } => {
            let (name, next) = match ended {
                Phase::Focus => ("Focus done", "Take a break"),
                Phase::Break => ("Break over", "Back to focus"),
            };
            (
                Icon::Timer,
                rgb(ORANGE),
                name,
                div().text_color(rgba(DIM)).child(next),
            )
        }
        Glance::Ended(was) => return ended(was, now),
    };
    (glyph, color, name.to_owned(), trailing)
}

/// What a tucked-away glance with no known end says as it goes: a zip is made, a download
/// stopped growing or was cancelled, a stay was switched off.
fn ended(was: &Glance, now: Instant) -> (Icon, Rgba, String, Div) {
    let (glyph, color, name, _) = parts(was, now);
    let (glyph, color, word) = match was {
        Glance::Archiving { .. } => (Icon::Tick, rgb(GREEN), "Done"),
        Glance::Downloading { .. } => (glyph, rgba(DIM), "Stopped"),
        Glance::Countdown { .. } => (glyph, color, "Off"),
        Glance::Downloaded { .. }
        | Glance::Connected { .. }
        | Glance::Disconnected { .. }
        | Glance::PhaseOver { .. }
        | Glance::ArchiveFailed { .. }
        | Glance::Notified { .. }
        | Glance::TextCopied { .. }
        | Glance::NoText { .. }
        | Glance::Ended(_) => (glyph, color, "Ended"),
    };
    (glyph, color, name, div().text_color(rgba(DIM)).child(word))
}

fn archive_glyph(verb: Verb) -> Icon {
    match verb {
        Verb::Zip => Icon::Zip,
        Verb::Extract => Icon::Archive,
    }
}

pub(super) fn glyph(form: Form) -> Icon {
    match form {
        Form::StemBuds => Icon::StemBuds,
        Form::Buds => Icon::Buds,
        Form::OverEar => Icon::Headphones,
        Form::Speaker => Icon::Speaker,
    }
}
