//! The line in the dropped notch: a volume or battery change that passes, or something that runs.
//! One rule decides between them: what you just did comes before what is going on.

use std::time::{Duration, Instant};

use model::glance::{Glance, Glances, Key};
use model::hud::{BatteryWatch, Hud, Lock, Power};

use crate::{Pulse, layout, sooner};

/// How long a change stays after the last one.
const LINGER: Duration = Duration::from_millis(1500);
const CHANGE_WIDTH: f32 = 280.0;
const PAIR_WIDTH: f32 = 440.0;

#[derive(Default)]
pub struct Status {
    change: Option<(Hud, Instant)>,
    /// What the line last said, which it keeps saying as it leaves.
    last: Option<Hud>,
    pub glances: Glances,
    battery: BatteryWatch,
}

impl Status {
    fn show(&mut self, hud: Hud, now: Instant) {
        self.last = Some(hud);
        self.change = Some((hud, now + LINGER));
    }

    pub(crate) fn volume(&mut self, level: f32, muted: bool, now: Instant) {
        self.show(Hud::Volume { level, muted }, now);
    }

    pub(crate) fn brightness(&mut self, level: f32, now: Instant) {
        self.show(Hud::Brightness(level), now);
    }

    pub(crate) fn power(&mut self, power: Power, now: Instant) {
        if let Some(battery) = self.battery.read(power, now) {
            self.show(Hud::Battery(battery), now);
        }
    }

    pub(crate) fn lock(&mut self, lock: Lock, now: Instant) {
        self.show(Hud::Lock(lock), now);
    }

    /// The change that shows, or that last did.
    pub fn change(&self) -> Option<Hud> {
        match self.glances.showing() {
            true => self.change.map(|(hud, _)| hud),
            false => self.last,
        }
    }

    pub fn is_change(&self) -> bool {
        self.change.is_some()
    }

    /// The line's size, while it has something to say.
    pub(crate) fn size(&self) -> Option<(f32, f32)> {
        let width = match (&self.change, self.glances.shown().count()) {
            (Some(_), _) | (None, 1) => CHANGE_WIDTH,
            (None, 0) => return None,
            (None, _) => PAIR_WIDTH,
        };
        Some((width, layout::LINE))
    }

    pub(crate) fn tick(&mut self, now: Instant, live: Vec<(Key, Glance)>) -> Pulse {
        self.change = self.change.filter(|(_, until)| *until > now);
        self.glances.sync_countdowns(live, now);
        self.glances.expire(now);
        let seconds = self.glances.shown().filter_map(|(_, glance)| match glance {
            Glance::Countdown { ends, .. } => ends.and_then(|ends| next_second(ends, now)),
            _ => None,
        });
        let next = sooner(
            self.change.map(|(_, until)| until),
            self.glances.next_expiry(now),
        );
        Pulse::new(false, sooner(next, seconds.min()))
    }
}

/// When a countdown to `ends` reads a new second.
pub(crate) fn next_second(ends: Instant, now: Instant) -> Option<Instant> {
    let left = ends.saturating_duration_since(now);
    let into = Duration::from_nanos(u64::from(left.subsec_nanos()));
    (!left.is_zero()).then(|| {
        now + if into.is_zero() {
            Duration::from_secs(1)
        } else {
            into
        }
    })
}
