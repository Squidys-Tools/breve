//! The HUDs, after Droppy's: when the volume, the brightness or the battery changes, Caps Lock or
//! Num Lock is pressed, or a zip fails with the Glance off, the notch drops down a little
//! wider and shows it (an icon and a bar of segments, or a label), then folds away.
//! Over the open notch the HUD sits on top of it instead. The rules are in `model::hud`.

use std::time::{Duration, Instant};

use gpui::{App, Context, Div, Entity, FontWeight, div, prelude::*, px, rgb, rgba};

use crate::autostart::RegString;
use crate::frame::{Mode, PEEK};
use crate::icons::{self, Icon};
use crate::log::LogErr;
use crate::os::{battery, brightness, keys, volume};
use crate::update;
use crate::{Island, config, log};
use model::archive::Verb;
use model::hud::{Battery, BatteryWatch, Hud, Lock, LockKey, Power, SEGMENTS, Saver, lit};
use model::update::{Check, Nightly};

const VOLUME_KEYS: RegString<'static> = RegString::new(r"Software\breve", "VolumeKeys");
const LOCK_KEYS: RegString<'static> = RegString::new(r"Software\breve", "LockKeys");
/// How long a HUD stays after the last change.
const LINGER: Duration = Duration::from_millis(1500);
/// An update, the welcome or a failure says so once: it stays long enough to read and click.
const ONCE_LINGER: Duration = Duration::from_secs(6);
/// The notch's body while it shows a HUD: the peek's height, wider for the bar.
pub const SIZE: (f32, f32) = (280.0, PEEK.1);
const UNLIT: u32 = 0xffffff33;
pub(crate) const GREEN: u32 = 0x34c759;
pub(crate) const RED: u32 = 0xff453a;
/// The battery cell's amber while Energy Saver is on, as Windows draws its own.
const SAVER: u32 = 0xffd60a;

#[derive(Default)]
pub struct State {
    shown: Option<Hud>,
    /// The one shown has had its time; it stays only for the notch to leave with it.
    over: bool,
    /// Bumped on every new HUD, so only the latest one's timer folds it away.
    generation: u64,
    battery: BatteryWatch,
}

impl State {
    pub fn is_shown(&self) -> bool {
        self.shown.is_some() && !self.over
    }

    /// The notch has gone, or stays with something else: a HUD that is over is forgotten.
    pub(crate) fn let_go(&mut self) {
        if self.over {
            self.shown = None;
            self.over = false;
        }
    }

    /// The update HUD is up: a click on the notch opens the settings, where the restart is.
    pub fn shows_update(&self) -> bool {
        match self.shown.filter(|_| !self.over) {
            Some(Hud::Update(_)) => true,
            Some(
                Hud::UpdateCheck(_)
                | Hud::Volume { .. }
                | Hud::Brightness(_)
                | Hud::Battery(_)
                | Hud::Welcome
                | Hud::Lock(_)
                | Hud::ArchiveFailed(_),
            )
            | None => false,
        }
    }
}

/// What the island must do in turn for a change the HUD made.
pub(crate) enum Effect {
    /// A HUD came up: the notch drops to show it, or the open notch redraws under it.
    Shown,
    /// The HUD folded away: the notch goes back to what it was showing.
    Done,
}

pub enum Event {
    Volume { level: f32, muted: bool },
    Brightness(u8),
    Power(Power),
    Saver(Saver),
    Update(Nightly),
    UpdateCheck(Check),
    Welcome,
    Lock(Lock),
    ArchiveFailed(Verb),
}

/// breve has the volume keys unless switched off (`VolumeKeys` = `off`).
pub fn takes_volume_keys() -> bool {
    VOLUME_KEYS.value().as_deref() != Some("off")
}

pub fn set_volume_keys(on: bool) -> crate::os::Result<()> {
    if on {
        VOLUME_KEYS.remove()?;
    } else {
        VOLUME_KEYS.set("off")?;
    }
    keys::take_volume(on && !config::get().no_keys);
    Ok(())
}

/// Caps Lock and Num Lock show a HUD unless switched off (`LockKeys` = `off`).
pub fn shows_lock_keys() -> bool {
    LOCK_KEYS.value().as_deref() != Some("off")
}

pub fn set_lock_keys(on: bool) -> crate::os::Result<()> {
    if on {
        LOCK_KEYS.remove()?;
    } else {
        LOCK_KEYS.set("off")?;
    }
    keys::watch_locks(on && !config::get().no_lock_hud);
    Ok(())
}

/// Start watching the volume and lock keys, the brightness and the battery, and show what they
/// report.
pub fn start(cx: &mut App, island: &Entity<Island>) {
    let (events, heard) = async_channel::unbounded();
    let sound = events.clone();
    volume::start(move |level, muted| {
        sound.try_send(Event::Volume { level, muted }).log_err();
    });
    keys::take_volume(takes_volume_keys() && !config::get().no_keys);
    let locks = events.clone();
    keys::on_lock(move |lock| {
        locks.try_send(Event::Lock(lock)).log_err();
    });
    keys::watch_locks(shows_lock_keys() && !config::get().no_lock_hud);
    let light = events.clone();
    brightness::watch(move |percent| {
        light.try_send(Event::Brightness(percent)).log_err();
    });
    battery::watch(move |reading| {
        let event = match reading {
            battery::Reading::Power(power) => Event::Power(power),
            battery::Reading::Saver(saver) => Event::Saver(saver),
        };
        events.try_send(event).log_err();
    });
    crate::app::forward(cx, island, heard, |island, event, cx| {
        island.update_hud(cx, |hud, mode, cx| hud.show(event, mode, cx));
    });
}

impl State {
    /// Show what `event` reports; `mode` is the island's, for the log.
    pub(crate) fn show(
        &mut self,
        event: Event,
        mode: Mode,
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        let hud = match event {
            Event::Volume { level, muted } => Hud::Volume { level, muted },
            Event::Brightness(percent) => Hud::Brightness(f32::from(percent) / 100.0),
            Event::Power(power) => Hud::Battery(self.battery.read(power, Instant::now())?),
            Event::Saver(saver) => Hud::Battery(self.battery.saver(saver, Instant::now())?),
            Event::Update(version) => Hud::Update(version),
            Event::UpdateCheck(check) => Hud::UpdateCheck(check),
            Event::Welcome => Hud::Welcome,
            Event::Lock(lock) => Hud::Lock(lock),
            Event::ArchiveFailed(verb) => Hud::ArchiveFailed(verb),
        };
        let linger = match hud {
            Hud::Update(_) | Hud::UpdateCheck(_) | Hud::Welcome | Hud::ArchiveFailed(_) => {
                ONCE_LINGER
            }
            Hud::Volume { .. } | Hud::Brightness(_) | Hud::Battery(_) | Hud::Lock(_) => LINGER,
        };
        log(&format!("hud {hud:?} (mode {mode:?})"));
        self.shown = Some(hud);
        self.over = false;
        self.generation += 1;
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(linger).await;
            this.update(cx, |island, cx| {
                island.update_hud(cx, |hud, _, _| hud.expire(generation));
            })
            .ok();
        })
        .detach();
        Some(Effect::Shown)
    }

    /// The timer of the HUD `generation` is up: it folds away, unless a newer one replaced it.
    fn expire(&mut self, generation: u64) -> Option<Effect> {
        if self.generation != generation {
            return None;
        }
        self.over = true;
        Some(Effect::Done)
    }

    /// The HUD in the dropped notch, if one is showing.
    pub(crate) fn peek(&self) -> Option<Div> {
        let hud = self.shown?;
        Some(
            row(hud)
                .w(px(SIZE.0))
                .h(px(SIZE.1))
                .flex_shrink_0()
                .px(px(16.0)),
        )
    }

    /// The HUD over the top of the open notch, if one is showing.
    pub(crate) fn over_tray(&self) -> Option<Div> {
        let hud = self.shown.filter(|_| !self.over)?;
        Some(
            div()
                .absolute()
                .top(px(8.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    row(hud)
                        .w(px(SIZE.0 - 24.0))
                        .h(px(SIZE.1))
                        .px(px(14.0))
                        .rounded_full()
                        .bg(rgb(0x000000))
                        .border_1()
                        .border_color(rgba(0xffffff1f)),
                ),
        )
    }
}

/// An icon on the left, the value on the right.
fn row(hud: Hud) -> Div {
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
                .child(bar(if muted { 0.0 } else { level }))
        }
        Hud::Brightness(level) => base.child(icon(Icon::Brightness)).child(bar(level)),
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

fn icon(i: Icon) -> gpui::Svg {
    icons::icon(i, 16.0, rgb(0xffffff))
}

/// Droppy's bar: a row of short dashes, lit up to the level.
fn bar(level: f32) -> Div {
    let lit = lit(level);
    div()
        .flex_1()
        .flex()
        .flex_row()
        .gap(px(3.0))
        .children((0..SEGMENTS).map(|i| {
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
