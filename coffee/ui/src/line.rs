//! The line in the dropped notch: an icon, what it is about, and where that stands.

use breve_core::{App, Look, layout};
use coffee::*;
use model::archive::Verb;
use model::focus::{self, Phase};
use model::glance::{Countdown, Glance};
use model::headset::{Form, Power};
use model::hud::{Battery, Hud, Lock, LockKey, SEGMENTS, lit};
use model::stay_awake;
use model::transform::size;

use crate::playing::{bars, picture};
use crate::style::*;
use crate::{Icon, icon};

pub fn line(app: &App, art: Option<&Pixels>, look: Look) -> Node {
    let files = app.ledge.ledge.len();
    let inside = if let Some(change) = app.status.change().filter(|_| says_change(app)) {
        vec![self::change(change)]
    } else if app.status.glances.shown().next().is_some() {
        let mut parts = Vec::new();
        for (at, (_, glance)) in app.status.glances.shown().enumerate() {
            if at > 0 {
                parts.push(row().w(1).h(14).bg(rgba(0xffffff2e)));
            }
            parts.push(self::glance(app, glance));
        }
        parts
    } else if let Some(title) = app.player.playing.hint() {
        let count = (files > 0).then(|| text(files).size(BODY).color(DIM));
        vec![
            row()
                .grow()
                .items_center()
                .gap(6)
                .child(picture(art, 20.0, 5.0))
                .child(text(title).size(BODY).grow().truncate())
                .child(count)
                .child(bars(app, 14.0, 3.0)),
        ]
    } else {
        let label = if files == 0 {
            "Breve".into()
        } else {
            format!("{files} on ledge")
        };
        vec![row().grow().justify_center().child(text(label).size(BODY))]
    };
    row()
        .absolute()
        .left(0)
        .bottom(0)
        .w(look.width)
        .h(layout::LINE)
        .px(14)
        .gap(12)
        .items_center()
        .opacity(look.line)
        .children(inside)
}

/// A change that passed stays in the line while the notch leaves with it, unless something else has the
/// line by then.
fn says_change(app: &App) -> bool {
    app.status.is_change() || app.notch.mode() == breve_core::Mode::Hidden
}

fn said(glyph: Node, name: &str, end: Node) -> Node {
    row()
        .grow()
        .items_center()
        .gap(8)
        .child(glyph)
        .child(words(name).grow().truncate())
        .child(end.shrink(0.0))
}

fn end(value: impl std::fmt::Display) -> Node {
    text(value)
        .size(BODY)
        .font(Font::TABULAR)
        .color(rgba(0xffffffb3))
}

fn change(hud: Hud) -> Node {
    let glyph = |glyph, color| icon(glyph, 16.0, color);
    let level = |glyph, share: f32| {
        row()
            .grow()
            .items_center()
            .gap(12)
            .child(icon(glyph, 16.0, INK))
            .child(
                row()
                    .grow()
                    .items_center()
                    .gap(3)
                    .children((0..SEGMENTS).map(|dash| {
                        row()
                            .key(format!("dash-{dash}"))
                            .grow()
                            .h(3)
                            .rounded_full()
                            .bg(if dash < lit(share) { INK } else { LIT })
                            .transition(Spring::SNAPPY)
                    })),
            )
    };
    match hud {
        Hud::Volume { muted: true, .. } => level(Icon::VolumeMute, 0.0),
        Hud::Volume { level: share, .. } => {
            let glyph = match share {
                0.0 => Icon::VolumeOff,
                share if share < 0.5 => Icon::VolumeLow,
                _ => Icon::VolumeHigh,
            };
            level(glyph, share)
        }
        Hud::Brightness(share) => level(Icon::Brightness, share),
        Hud::Battery(battery) => {
            let (name, percent, color) = match battery {
                Battery::Charging(percent) => ("Charging", Some(percent), GREEN),
                Battery::Low {
                    percent,
                    saver: true,
                } => ("Low, Energy Saver on", Some(percent), RED),
                Battery::Low {
                    percent,
                    saver: false,
                } => ("Low battery", Some(percent), RED),
                Battery::Full => ("Fully charged", Some(100), GREEN),
                Battery::Saver { on: true, percent } => ("Energy Saver on", percent, ORANGE),
                Battery::Saver { on: false, percent } => ("Energy Saver off", percent, GREEN),
            };
            row()
                .grow()
                .items_center()
                .gap(8)
                .child(words(name).grow())
                .child(percent.map(|percent| end(format!("{percent}%"))))
                .child(percent.map(|percent| cell(percent, color)))
        }
        Hud::Lock(Lock { key, on }) => {
            let name = match key {
                LockKey::Caps => "Caps Lock",
                LockKey::Num => "Num Lock",
            };
            let (face, state) = if on {
                (Icon::Lock, "On")
            } else {
                (Icon::Unlock, "Off")
            };
            said(glyph(face, INK), name, end(state))
        }
        Hud::Update(version) => said(
            glyph(Icon::Download, INK),
            "Update ready",
            end(format!("Breve {}", version.short())),
        ),
        Hud::UpdateCheck(_) => said(glyph(Icon::Download, INK), "Checking for updates", end("")),
        Hud::Welcome => said(
            glyph(Icon::Tray, INK),
            "Rest the cursor up here",
            end("Breve"),
        ),
        Hud::ArchiveFailed(verb) => said(glyph(Icon::Zip, RED), verb.failure(), end("")),
    }
}

/// A battery filled to its charge.
fn cell(percent: u8, color: Color) -> Node {
    let charge = (20.0 * f32::from(percent.min(100)) / 100.0).max(2.0);
    row()
        .items_center()
        .gap(1)
        .child(
            row()
                .w(24)
                .h(12)
                .p(1)
                .rounded(3)
                .border(1, rgba(0xffffff8c))
                .child(row().w(charge).h_full().rounded(1.5).bg(color)),
        )
        .child(row().w(2).h(4).rounded(1).bg(rgba(0xffffff8c)))
}

fn headset(form: Form) -> Icon {
    match form {
        Form::StemBuds => Icon::StemBuds,
        Form::Buds => Icon::Buds,
        Form::OverEar => Icon::Headphones,
        Form::Speaker => Icon::Speaker,
    }
}

fn archive(verb: Verb) -> Icon {
    match verb {
        Verb::Zip => Icon::Zip,
        Verb::Extract => Icon::Archive,
    }
}

fn glance(app: &App, glance: &Glance) -> Node {
    let glyph = |glyph, color| icon(glyph, 16.0, color);
    match glance {
        Glance::Downloading { name, bytes } => {
            said(glyph(Icon::Download, INK), name, end(size(*bytes)))
        }
        Glance::Downloaded { name, .. } => said(glyph(Icon::Tick, GREEN), name, end("Done")),
        Glance::Connected { name, form, power } => {
            let charge = power.and_then(Power::lowest);
            let state = match charge {
                Some(percent) => row()
                    .items_center()
                    .gap(6)
                    .child(end(format!("{percent}%")))
                    .child(cell(percent, if percent <= 20 { RED } else { GREEN })),
                None => end("Connected"),
            };
            said(glyph(headset(*form), INK), name, state)
        }
        Glance::Disconnected { name, form } => {
            said(glyph(headset(*form), DIM), name, end("Disconnected"))
        }
        Glance::Archiving {
            verb,
            name,
            percent,
        } => said(glyph(archive(*verb), INK), name, end(format!("{percent}%"))),
        Glance::ArchiveFailed { verb, name } => said(
            glyph(archive(*verb), RED),
            name,
            end(verb.failure()).color(RED),
        ),
        Glance::Notified { app, title, .. } => said(glyph(Icon::Bell, BLUE), title, end(app)),
        Glance::TextCopied { line } => said(glyph(Icon::CopyText, GREEN), line, end("Copied")),
        Glance::NoText { why } => said(glyph(Icon::CopyText, RED), why, end("")),
        Glance::Countdown { what, ends } => {
            let left = ends.map(|ends| ends.saturating_duration_since(app.now()));
            let (face, color, name, clock) = match what {
                Countdown::Focus => (Icon::Timer, ORANGE, "Focus", left.map(focus::clock)),
                Countdown::Break => (Icon::Timer, GREEN, "Break", left.map(focus::clock)),
                Countdown::Awake => (Icon::Coffee, ORANGE, "Awake", left.map(stay_awake::clock)),
            };
            said(
                glyph(face, color),
                name,
                end(clock.unwrap_or_else(|| "On".into())),
            )
        }
        Glance::PhaseOver { ended } => {
            let (name, next) = match ended {
                Phase::Focus => ("Focus done", "Take a break"),
                Phase::Break => ("Break over", "Back to focus"),
            };
            said(glyph(Icon::Timer, ORANGE), name, end(next))
        }
        Glance::Ended(was) => self::glance(app, was),
    }
}
