//! How a HUD's line looks: an icon on the left, the value on the right.

use gpui::{Div, FontWeight, div, prelude::*, px, rgb, rgba};

use super::outputs_list::name_of;
use super::{GREEN, RED};
use crate::icons::{self, Icon};
use crate::update;
use model::hud::{Battery, Hud, Lock, LockKey, SEGMENTS, lit};
use model::update::Check;

/// The short bar beside an output's name.
const OUTPUT_SEGMENTS: usize = 8;
const OUTPUT_BAR: f32 = 64.0;
const UNLIT: u32 = 0xffffff33;
/// The battery cell's amber while Energy Saver is on, as Windows draws its own.
const SAVER: u32 = 0xffd60a;

/// An icon on the left, the value on the right. `playing` is the output's, for the line that
/// names it.
pub(super) fn row(hud: Hud, playing: Option<(Icon, String)>) -> Div {
    let base = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .text_color(rgb(0xffffff));
    match hud {
        Hud::Volume { level, muted } => {
            let glyph = match level {
                _ if muted => Icon::VolumeMute,
                0.0 => Icon::VolumeOff,
                l if l < 0.5 => Icon::VolumeLow,
                _ => Icon::VolumeHigh,
            };
            base.child(icon(glyph))
                .child(bar(if muted { 0.0 } else { level }, SEGMENTS).flex_1())
        }
        Hud::Output { level, muted } => {
            let (glyph, name) = playing.unwrap_or((Icon::VolumeHigh, String::new()));
            base.text_xs()
                .child(icon(glyph))
                .child(name_of(name))
                .child(
                    bar(if muted { 0.0 } else { level }, OUTPUT_SEGMENTS)
                        .w(px(OUTPUT_BAR))
                        .flex_none(),
                )
        }
        Hud::Brightness(level) => base
            .child(icon(Icon::Brightness))
            .child(bar(level, SEGMENTS).flex_1()),
        Hud::Battery(battery) => {
            let (label, percent, fill) = match battery {
                Battery::Charging(p) => ("Charging", Some(p), GREEN),
                Battery::Low { percent, saver } => {
                    let label = if saver {
                        "Low, Energy Saver on"
                    } else {
                        "Low battery"
                    };
                    (label, Some(percent), RED)
                }
                Battery::Full => ("Fully charged", Some(100), GREEN),
                Battery::Saver { on, percent } => {
                    let label = if on {
                        "Energy Saver on"
                    } else {
                        "Energy Saver off"
                    };
                    (label, percent, if on { SAVER } else { GREEN })
                }
            };
            base.text_xs()
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label),
                )
                .children(percent.map(|percent| {
                    div()
                        .text_color(rgba(0xffffffb3))
                        .child(format!("{percent}%"))
                }))
                .children(percent.map(|percent| cell(percent, fill)))
        }
        Hud::Update(version) => base
            .text_xs()
            .child(icon(Icon::Download))
            .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(
                if update::way().installs() {
                    "Update ready"
                } else {
                    "Update available"
                },
            ))
            .child(
                div()
                    .text_color(rgba(0xffffffb3))
                    .child(format!("Breve {}", version.short())),
            ),
        Hud::UpdateCheck(check) => {
            let (label, color) = match check {
                Check::Checking => ("Checking for updates", 0xffffff),
                Check::UpToDate => ("Breve is up to date", GREEN),
                Check::Failed => ("Couldn't check for updates", RED),
                Check::Installing => ("Installing the update", 0xffffff),
                Check::InstallFailed => ("Couldn't install the update", RED),
            };
            base.text_xs()
                .child(icons::icon(Icon::Download, 16.0, rgb(color)))
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label),
                )
        }
        Hud::Welcome => base
            .text_xs()
            .child(icon(Icon::Tray))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Rest the cursor up here"),
            )
            .child(div().text_color(rgba(0xffffffb3)).child("Breve")),
        Hud::Lock(Lock { key, on }) => base
            .text_xs()
            .child(icon(if on { Icon::Lock } else { Icon::Unlock }))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(match key {
                        LockKey::Caps => "Caps Lock",
                        LockKey::Num => "Num Lock",
                    }),
            )
            .child(
                div()
                    .text_color(rgba(0xffffffb3))
                    .child(if on { "On" } else { "Off" }),
            ),
        Hud::ArchiveFailed(verb) => base
            .text_xs()
            .child(icons::icon(Icon::Zip, 16.0, rgb(RED)))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(verb.failure()),
            ),
    }
}

pub(super) fn icon(i: Icon) -> gpui::Svg {
    icons::icon(i, 16.0, rgb(0xffffff))
}

/// Droppy's bar: a row of short dashes, lit up to the level.
fn bar(level: f32, segments: usize) -> Div {
    let lit = lit(level, segments);
    div()
        .flex()
        .flex_row()
        .gap(px(3.0))
        .children((0..segments).map(|i| {
            div().flex_1().h(px(3.0)).rounded_full().bg(if i < lit {
                rgba(0xffffffff)
            } else {
                rgba(UNLIT)
            })
        }))
}

/// A battery drawn as a cell filled to its charge, with the terminal on its right.
pub(crate) fn cell(percent: u8, fill: u32) -> Div {
    let inner = 20.0 * f32::from(percent.min(100)) / 100.0;
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(1.0))
        .child(
            div()
                .w(px(24.0))
                .h(px(12.0))
                .p(px(1.0))
                .rounded(px(3.0))
                .border_1()
                .border_color(rgba(0xffffff8c))
                .child(
                    div()
                        .w(px(inner.max(2.0)))
                        .h_full()
                        .rounded(px(1.5))
                        .bg(rgb(fill)),
                ),
        )
        .child(
            div()
                .w(px(2.0))
                .h(px(4.0))
                .rounded(px(1.0))
                .bg(rgba(0xffffff8c)),
        )
}
