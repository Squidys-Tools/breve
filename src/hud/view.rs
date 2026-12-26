//! How a HUD's line looks: an icon on the left, the value on the right.

use gpui::{Div, FontWeight, div, prelude::*, px, rgb, rgba};

use super::level::level as level_bar;
use super::{GREEN, RED};
use crate::icons::{self, Icon};
use crate::update;
use model::hud::{Battery, Hud, Lock, LockKey};
use model::update::Check;

/// The battery cell's amber while Energy Saver is on, as Windows draws its own.
const SAVER: u32 = 0xffd60a;

/// An icon on the left, the value on the right.
pub(super) fn row(hud: Hud) -> Div {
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
                .child(level_bar("volume", if muted { 0.0 } else { level }))
        }
        Hud::Brightness(level) => base
            .child(icon(Icon::Brightness))
            .child(level_bar("brightness", level)),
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
