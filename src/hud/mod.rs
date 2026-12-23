//! The HUDs, after Droppy's: when the volume, the brightness or the battery changes, Caps Lock or
//! Num Lock is pressed, or a zip fails with the Glance off, the notch drops down a little
//! wider and shows it (an icon and a bar of segments, or a label), then folds away.
//! Over the open notch the HUD sits on top of it instead. The rules are in `model::hud`.
//! The volume's opens into the list of sound outputs ([`switcher`]).

mod outputs_list;
mod switcher;
mod view;

use std::time::{Duration, Instant};

use gpui::{AnyElement, App, Context, Div, Entity, div, prelude::*, px, rgb, rgba};

use crate::autostart::RegString;
use crate::frame::{Mode, PEEK};
use crate::island::PEEK_LINGER;
use crate::log::LogErr;
use crate::os::{battery, brightness, keys, volume};
use crate::{Island, config, log, os};
use model::archive::Verb;
use model::hud::{BatteryWatch, Hud, Lock, Power, Saver};
use model::spring::SpringConfig;
use model::update::{Check, Nightly};
use switcher::{Place, Switcher};
pub(crate) use switcher::{SHORTCUT, Tap};
pub(crate) use view::cell;
use view::row;

const VOLUME_KEYS: RegString<'static> = RegString::new(r"Software\breve", "VolumeKeys");
const LOCK_KEYS: RegString<'static> = RegString::new(r"Software\breve", "LockKeys");
/// How long a HUD stays after the last change.
const LINGER: Duration = Duration::from_millis(1500);
/// An update, the welcome or a failure says so once: it stays long enough to read and click.
const ONCE_LINGER: Duration = Duration::from_secs(6);
/// The notch's body while it shows a HUD: the peek's height, wider for the bar.
pub const SIZE: (f32, f32) = (280.0, PEEK.1);
pub(crate) const GREEN: u32 = 0x34c759;
pub(crate) const RED: u32 = 0xff453a;

#[derive(Default)]
pub struct State {
    shown: Option<Hud>,
    /// The one shown has had its time; it stays only for the notch to leave with it.
    over: bool,
    /// Bumped on every new HUD, so only the latest one's timer folds it away.
    generation: u64,
    battery: BatteryWatch,
    switcher: Switcher,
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
            self.switcher.put_away(Place::Drop);
        }
    }

    /// The dropped notch's size while it shows a HUD: taller while the outputs' list is open.
    pub(crate) fn size(&self) -> (f32, f32) {
        (SIZE.0, SIZE.1 + self.switcher.height(Place::Drop))
    }

    /// How the dropped notch springs to that size.
    pub(crate) fn motion(&self) -> SpringConfig {
        if !self.switcher.grew(Place::Drop) {
            SpringConfig::ISLAND
        } else if self.switcher.is_open(Place::Drop) {
            SpringConfig::OPEN
        } else {
            SpringConfig::FOLD
        }
    }

    /// The line stays at the notch's top, in full, while the list opens and closes under it.
    pub(crate) fn holds_line(&self) -> bool {
        self.shown.is_some() && self.switcher.grew(Place::Drop)
    }

    pub(crate) fn step(&mut self, dt: f32) -> bool {
        self.switcher.step(dt)
    }

    /// The list is down from the volume's drop, and not leaving with it.
    fn list_is_down(&self) -> bool {
        !self.over && self.switcher.is_open(Place::Drop)
    }

    /// The update HUD is up: a click on the notch opens the settings, where the restart is.
    pub fn shows_update(&self) -> bool {
        match self.shown.filter(|_| !self.over) {
            Some(Hud::Update(_)) => true,
            Some(
                Hud::UpdateCheck(_)
                | Hud::Volume { .. }
                | Hud::Output { .. }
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
    /// The outputs' list opened or closed, or what it shows changed.
    Refit,
    /// The outputs' list opened on the open notch's Home.
    ShowHome,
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

fn volume_hud((level, muted): (f32, bool)) -> Hud {
    Hud::Volume { level, muted }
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
    switcher::start(cx, island);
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
            Event::Volume { level, muted } => {
                let level = (level, muted);
                if self
                    .switcher
                    .heard(level, self.shown.filter(|_| !self.over))
                {
                    return None;
                }
                let hud = volume_hud(level);
                if self.list_is_down() {
                    self.shown = Some(hud);
                    return Some(Effect::Refit);
                }
                hud
            }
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
            Hud::Volume { .. }
            | Hud::Output { .. }
            | Hud::Brightness(_)
            | Hud::Battery(_)
            | Hud::Lock(_) => LINGER,
        };
        log(&format!("hud {hud:?} (mode {mode:?})"));
        self.switcher.put_away(Place::Drop);
        self.shown = Some(hud);
        self.over = false;
        self.book(linger, cx);
        Some(Effect::Shown)
    }

    /// The HUD goes after `after`, in place of any time it had.
    fn book(&mut self, after: Duration, cx: &mut Context<Island>) {
        self.generation += 1;
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            this.update(cx, |island, cx| {
                let looked_at = island.hwnd.is_some_and(os::cursor_over);
                island.update_hud(cx, |hud, _, cx| hud.expire(generation, looked_at, cx));
            })
            .ok();
        })
        .detach();
    }

    /// The timer of the HUD `generation` is up: it folds away, unless a newer one replaced it, or
    /// the cursor is on one that can be clicked.
    fn expire(
        &mut self,
        generation: u64,
        looked_at: bool,
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        if self.generation != generation {
            return None;
        }
        if looked_at && self.shown.is_some_and(|hud| self.opens_list(hud)) {
            self.book(PEEK_LINGER, cx);
            return None;
        }
        self.over = true;
        Some(Effect::Done)
    }

    /// The HUD in the dropped notch, `height` tall this frame, if one is showing.
    pub(crate) fn peek(&self, height: f32, cx: &mut Context<Island>) -> Option<AnyElement> {
        let hud = self.shown?;
        let line = row(hud, self.playing())
            .w(px(SIZE.0))
            .h(px(SIZE.1))
            .flex_shrink_0()
            .px(px(16.0));
        // The output's own line has its icon already.
        let end = match hud {
            Hud::Volume { .. } => self.playing_glyph(),
            _ => None,
        };
        Some(match self.opens_list(hud) {
            true => self.volume_drop(line.children(end), height, cx),
            false => line.into_any_element(),
        })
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
                    row(hud, self.playing())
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
