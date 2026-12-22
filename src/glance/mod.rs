//! Glance, after Droppy's: while a browser download, a zip of breve's or a kit's
//! countdown runs, or for a moment when Bluetooth audio connects or leaves, the notch stays down a
//! little wider and shows it. The rules are in `model::glance`; this hears the watchers, follows
//! what the kits say runs, and keeps the notch down while any show: one that runs on tucks away
//! after a moment and comes back near its end. With them off, a failed zip still says so, in a HUD.

mod card;
mod downloads;
mod view;

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{App, Context, Entity};

use crate::autostart::RegString;
use crate::booking::Booking;
use crate::headset::art::Art;
use crate::log::LogErr;
use crate::os::earbuds::{self, Change};
use crate::{Island, headset, hud, log};
use model::glance::{Glance, Glances, Key};
use model::headset::{Form, Power};

/// Saved under Glance's first name.
const SETTING: RegString<'static> = RegString::new(r"Software\breve", "LiveActivities");
static ENABLED: AtomicBool = AtomicBool::new(true);
static EVENTS: OnceLock<async_channel::Sender<Event>> = OnceLock::new();

pub enum Event {
    Set(Key, Glance),
    Remove(Key),
    /// A connected device's battery changed.
    Battery {
        key: Key,
        /// Its name and shape, should it come back.
        device: (String, Form),
        was: Option<Power>,
        power: Power,
    },
}

/// What the island does when the glances say so.
pub(crate) enum Effect {
    /// They changed at this instant: refresh them, and refit or fold the notch to match.
    Changed(Instant),
}

#[derive(Default)]
pub struct State {
    list: Glances,
    /// What showed before the last change, for the notch to leave with if that sends it away.
    before: Option<Glances>,
    /// Bumped on every change, so only the latest timer expires the passing ones.
    generation: u64,
    /// A fullscreen app had the screen at the last change: stay out of its way.
    held_back: bool,
    /// The headsets' turntables, and when the card showing first drew, for its one spin.
    art: Art,
    card_since: Cell<Option<Instant>>,
    /// A countdown's next second, while one shows.
    ticking: Booking,
}

/// On unless switched off (`Glance` = `off`).
pub fn is_enabled() -> bool {
    SETTING.value().as_deref() != Some("off")
}

pub fn set_enabled(on: bool) -> crate::os::Result<()> {
    if on {
        SETTING.remove()?;
    } else {
        SETTING.set("off")?;
    }
    ENABLED.store(on, Ordering::Relaxed);
    Ok(())
}

/// Tell the glances `event` from any thread, once they have started.
pub(crate) fn tell(event: Event) {
    if let Some(events) = EVENTS.get() {
        events.try_send(event).log_err();
    }
}

/// Start watching the Downloads folder and Bluetooth audio.
pub fn start(cx: &mut App, island: &Entity<Island>) {
    ENABLED.store(is_enabled(), Ordering::Relaxed);
    let (events, heard) = async_channel::unbounded();
    if EVENTS.set(events.clone()).is_err() {
        log("glances started twice");
    }
    downloads::watch(events.clone());
    if let Some(fake) = headset::fake() {
        let (name, form, power) = (fake.name, fake.form, fake.power);
        let glance = Glance::Connected { name, form, power };
        let key = Key::Device("fake".into());
        events.try_send(Event::Set(key, glance)).log_err();
    }
    earbuds::watch(move |seen| {
        let key = Key::Device(seen.container);
        let form = headset::catalog().identify(&seen.identity).form;
        let (name, power) = (seen.identity.name, seen.power);
        let event = match (seen.change, power) {
            (Change::Connected, _) => Event::Set(key, Glance::Connected { name, form, power }),
            (Change::Disconnected, _) => Event::Set(key, Glance::Disconnected { name, form }),
            (Change::Battery { was }, Some(power)) => Event::Battery {
                key,
                device: (name, form),
                was,
                power,
            },
            (Change::Battery { .. }, None) => return,
        };
        events.try_send(event).log_err();
    });
    crate::app::forward(cx, island, heard, |island, event, cx| {
        if let Event::Set(_, Glance::ArchiveFailed { verb, .. }) = event
            && !ENABLED.load(Ordering::Relaxed)
        {
            let failed = hud::Event::ArchiveFailed(verb);
            return island.update_hud(cx, |hud, mode, cx| hud.show(failed, mode, cx));
        }
        island.update_glances(cx, |glance| glance.hear(event, Instant::now()));
    });
}

impl State {
    fn hear(&mut self, event: Event, now: Instant) -> Option<Effect> {
        if !ENABLED.load(Ordering::Relaxed) {
            return None;
        }
        match event {
            Event::Set(key, glance) => {
                log(&format!("glance {key:?} {glance:?}"));
                self.list.set(key, glance, now);
            }
            Event::Remove(key) => {
                log(&format!("glance {key:?} gone"));
                self.list.remove(&key, now);
            }
            Event::Battery {
                key,
                device,
                was,
                power,
            } => {
                log(&format!("glance {key:?} battery {was:?} -> {power:?}"));
                if !self.list.battery(key, device, was, power, now) {
                    return None;
                }
            }
        }
        Some(Effect::Changed(now))
    }

    /// The kits' countdowns are `live`: the notch follows when that changes what it shows.
    pub(crate) fn sync_countdowns(
        &mut self,
        live: Vec<(Key, Glance)>,
        now: Instant,
    ) -> Option<Effect> {
        if !ENABLED.load(Ordering::Relaxed) {
            return None;
        }
        (self.list.sync_countdowns(live, now)).then_some(Effect::Changed(now))
    }

    /// Show a glance of breve's own, as if a watcher had heard it.
    pub(crate) fn show(&mut self, key: Key, glance: Glance, now: Instant) -> Option<Effect> {
        self.hear(Event::Set(key, glance), now)
    }

    fn show_download(&mut self, key: &Key, path: PathBuf) -> Effect {
        log(&format!("glance {key:?} shown in folder"));
        crate::island::chip::show_in_folder(path);
        let now = Instant::now();
        self.list.remove(key, now);
        Effect::Changed(now)
    }

    /// Expire what has passed and book the next expiry. `hidden_at_rest` is the island resting
    /// hidden; only then is `fullscreen` asked whether to hold the glances back.
    pub(crate) fn refresh(
        &mut self,
        now: Instant,
        hidden_at_rest: bool,
        fullscreen: impl FnOnce() -> bool,
        cx: &mut Context<Island>,
    ) {
        if !ENABLED.load(Ordering::Relaxed) {
            self.list = Glances::default();
        }
        self.list.expire(now);
        self.release_art(cx);
        self.generation += 1;
        if let Some(at) = self.list.next_expiry(now) {
            let generation = self.generation;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(at.saturating_duration_since(now))
                    .await;
                this.update(cx, |this, cx| {
                    this.update_glances(cx, |glance| {
                        (glance.generation == generation).then(|| Effect::Changed(Instant::now()))
                    });
                })
                .ok();
            })
            .detach();
        }
        if hidden_at_rest && self.list.showing() {
            self.held_back = fullscreen();
        }
    }

    /// Keep what shows now: the change about to be made may send the notch away with it.
    pub(crate) fn keep(&mut self) {
        self.before = Some(self.list.clone());
    }

    /// The notch has gone, or stays to show what is there now.
    pub(crate) fn let_go(&mut self, cx: &mut Context<Island>) {
        if self.before.take().is_some() {
            self.release_art(cx);
        }
    }

    /// What the notch shows: the glances, or those it is leaving with.
    fn on_screen(&self) -> &Glances {
        self.before.as_ref().unwrap_or(&self.list)
    }

    /// The headsets' pictures go once no card needs them.
    fn release_art(&mut self, cx: &mut Context<Island>) {
        if self.on_screen().card().is_none() {
            self.card_since.set(None);
            self.art.release(cx);
        }
    }

    /// A glance shows and no fullscreen app held them back: they keep the notch down.
    pub(crate) fn hold_peek(&self) -> bool {
        self.list.showing() && !self.held_back
    }
}
