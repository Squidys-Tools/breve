//! The HUDs that grow out of the notch when the volume, brightness or battery changes, a lock
//! key is pressed, an update is ready, breve starts for the first time or a zip failed: what each
//! one shows, and which battery changes and key presses are worth showing.

use std::time::{Duration, Instant};

use crate::archive::Verb;
use crate::update::{Check, Nightly};

/// Segments in a HUD's bar, as in Droppy's.
pub const SEGMENTS: usize = 16;
/// A battery running down is low below each of these.
const LOW: [u8; 2] = [20, 10];
/// A battery HUD and a saver change this close together are one event, shown as one HUD.
const MERGE: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hud {
    /// The output device's volume, 0 to 1.
    Volume {
        level: f32,
        muted: bool,
    },
    /// The sound has just moved to another output, which plays at this volume.
    Output {
        level: f32,
        muted: bool,
    },
    /// The screen's brightness, 0 to 1.
    Brightness(f32),
    Battery(Battery),
    /// A newer nightly is downloaded; clicking the HUD opens the settings to restart into it.
    Update(Nightly),
    /// A check for updates asked for from the tray icon's menu: under way, or found none.
    UpdateCheck(Check),
    /// breve's first launch says where the notch is; clicking it opens the notch.
    Welcome,
    /// Caps Lock or Num Lock was just pressed.
    Lock(Lock),
    /// A zip or an extraction failed while the Glance, which would say so, are off.
    ArchiveFailed(Verb),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockKey {
    Caps,
    Num,
}

/// A lock key just pressed, and whether its lock is now on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lock {
    pub key: LockKey,
    pub on: bool,
}

/// Follows the lock keys as the keyboard hook sees them, before Windows applies them: a held key
/// repeats its key-down without a key-up, and only the first one toggles the lock.
#[derive(Default)]
pub struct LockWatch {
    caps_held: bool,
    num_held: bool,
}

impl LockWatch {
    /// `key` went down or up while its lock was `was_on`; the press, if this is a new one.
    pub fn key(&mut self, key: LockKey, down: bool, was_on: bool) -> Option<Lock> {
        let held = match key {
            LockKey::Caps => &mut self.caps_held,
            LockKey::Num => &mut self.num_held,
        };
        let pressed = down && !*held;
        *held = down;
        pressed.then_some(Lock { key, on: !was_on })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Battery {
    /// Just plugged in, at this percent.
    Charging(u8),
    /// Running down, at this percent; `saver` when Energy Saver came on with it.
    Low { percent: u8, saver: bool },
    /// Charged to 100% on the charger.
    Full,
    /// Energy Saver turned on or off, at this percent if known.
    Saver { on: bool, percent: Option<u8> },
}

/// One reading of the saver: Energy Saver's (Windows 11 24H2 on), or the older Battery Saver's
/// where Energy Saver is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saver {
    EnergySaver(bool),
    BatterySaver(bool),
}

/// How many of a bar's `segments` a level lights. Any sound or light at all lights one.
pub fn lit(level: f32, segments: usize) -> usize {
    let level = level.clamp(0.0, 1.0);
    let lit = (level * segments as f32).round() as usize;
    if level > 0.0 { lit.max(1) } else { 0 }
}

/// One reading of the battery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Power {
    pub percent: u8,
    pub plugged: bool,
}

/// Follows the battery's and the saver's readings and says when one is worth a HUD: plugging
/// in, falling below a low mark (or unplugging below it), reaching full on the charger, and the
/// saver turning on or off. The first reading of each only sets the baseline, so starting breve
/// shows nothing. A saver change that comes with a battery HUD joins it instead of following it.
#[derive(Default)]
pub struct BatteryWatch {
    last: Option<Power>,
    energy_saver: Option<bool>,
    battery_saver: Option<bool>,
    /// The last HUD this said to show, and when, for a saver change to join.
    said: Option<(Battery, Instant)>,
}

impl BatteryWatch {
    pub fn read(&mut self, power: Power, now: Instant) -> Option<Battery> {
        let saver_came_on = match self.recent(now) {
            Some(Battery::Saver { on, .. }) => on,
            Some(Battery::Low { .. } | Battery::Charging(_) | Battery::Full) | None => false,
        };
        let battery = match self.change(power)? {
            Battery::Low { percent, .. } => Battery::Low {
                percent,
                saver: saver_came_on,
            },
            battery @ (Battery::Charging(_) | Battery::Full | Battery::Saver { .. }) => battery,
        };
        self.said = Some((battery, now));
        Some(battery)
    }

    pub fn saver(&mut self, saver: Saver, now: Instant) -> Option<Battery> {
        let (seen, on) = match saver {
            Saver::EnergySaver(on) => (&mut self.energy_saver, on),
            Saver::BatterySaver(_) if self.energy_saver.is_some() => return None,
            Saver::BatterySaver(on) => (&mut self.battery_saver, on),
        };
        if seen.replace(on)? == on {
            return None;
        }
        let battery = match self.recent(now) {
            Some(Battery::Low { percent, .. }) if on => Battery::Low {
                percent,
                saver: true,
            },
            Some(Battery::Charging(_) | Battery::Full) if !on => return None,
            Some(
                Battery::Low { .. } | Battery::Charging(_) | Battery::Full | Battery::Saver { .. },
            )
            | None => Battery::Saver {
                on,
                percent: self.last.map(|power| power.percent.min(100)),
            },
        };
        self.said = Some((battery, now));
        Some(battery)
    }

    fn recent(&self, now: Instant) -> Option<Battery> {
        self.said
            .filter(|&(_, at)| now.saturating_duration_since(at) < MERGE)
            .map(|(battery, _)| battery)
    }

    fn change(&mut self, now: Power) -> Option<Battery> {
        let last = self.last.replace(now)?;
        let percent = now.percent.min(100);
        if now.plugged {
            if !last.plugged {
                return Some(if percent == 100 {
                    Battery::Full
                } else {
                    Battery::Charging(percent)
                });
            }
            return (percent == 100 && last.percent < 100).then_some(Battery::Full);
        }
        let crossed = last.plugged && LOW.iter().any(|&mark| percent < mark);
        (crossed || fell_low(last.percent, percent)).then_some(Battery::Low {
            percent,
            saver: false,
        })
    }
}

/// A battery going from `was` to `now` percent just fell below a low mark.
pub fn fell_low(was: u8, now: u8) -> bool {
    LOW.iter().any(|&mark| now < mark && was >= mark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_lights_a_segment_per_sixteenth_and_one_for_any_level() {
        assert_eq!(lit(0.0, SEGMENTS), 0);
        assert_eq!(lit(0.01, SEGMENTS), 1);
        assert_eq!(lit(0.5, SEGMENTS), 8);
        assert_eq!(lit(1.0, SEGMENTS), SEGMENTS);
        assert_eq!(lit(1.7, SEGMENTS), SEGMENTS);
        assert_eq!(lit(-1.0, SEGMENTS), 0);
        assert_eq!(lit(0.38, 8), 3);
    }

    #[test]
    fn plugging_in_low_and_full_show_and_nothing_else_does() {
        let at = |percent, plugged| Power { percent, plugged };
        let mut watch = BatteryWatch::default();
        let mut read = |power| watch.read(power, Instant::now());
        assert_eq!(
            read(at(50, false)),
            None,
            "the first reading is the baseline"
        );
        assert_eq!(read(at(49, false)), None);
        assert_eq!(read(at(49, true)), Some(Battery::Charging(49)));
        assert_eq!(read(at(99, true)), None);
        assert_eq!(read(at(100, true)), Some(Battery::Full));
        assert_eq!(read(at(100, true)), None);
        assert_eq!(read(at(100, false)), None, "unplugging is not news");
        assert_eq!(read(at(20, false)), None);
        assert_eq!(read(at(19, false)), Some(low(19, false)));
        assert_eq!(read(at(15, false)), None);
        assert_eq!(read(at(9, false)), Some(low(9, false)));
        assert_eq!(read(at(9, true)), Some(Battery::Charging(9)));
        assert_eq!(
            read(at(12, false)),
            Some(low(12, false)),
            "unplugged while low"
        );
    }

    #[test]
    fn a_held_lock_key_is_one_press_and_shows_the_lock_it_leaves() {
        let mut watch = LockWatch::default();
        let caps = |on| {
            Some(Lock {
                key: LockKey::Caps,
                on,
            })
        };
        assert_eq!(watch.key(LockKey::Caps, true, false), caps(true));
        assert_eq!(
            watch.key(LockKey::Caps, true, true),
            None,
            "auto-repeat is not a press"
        );
        assert_eq!(watch.key(LockKey::Caps, true, true), None);
        assert_eq!(
            watch.key(LockKey::Num, true, true),
            Some(Lock {
                key: LockKey::Num,
                on: false
            }),
            "each key is held on its own"
        );
        assert_eq!(watch.key(LockKey::Caps, false, true), None);
        assert_eq!(watch.key(LockKey::Num, false, false), None);
        assert_eq!(watch.key(LockKey::Caps, true, true), caps(false));
    }

    #[test]
    fn plugging_in_a_full_battery_says_full() {
        let mut watch = BatteryWatch::default();
        let now = Instant::now();
        watch.read(
            Power {
                percent: 100,
                plugged: false,
            },
            now,
        );
        assert_eq!(
            watch.read(
                Power {
                    percent: 100,
                    plugged: true
                },
                now
            ),
            Some(Battery::Full)
        );
    }

    fn low(percent: u8, saver: bool) -> Battery {
        Battery::Low { percent, saver }
    }

    fn on_battery(percent: u8) -> Power {
        Power {
            percent,
            plugged: false,
        }
    }

    #[test]
    fn the_saver_shows_when_it_turns_on_or_off_but_not_at_startup_or_between_levels() {
        let now = Instant::now();
        let mut watch = BatteryWatch::default();
        watch.read(on_battery(60), now);
        assert_eq!(
            watch.saver(Saver::EnergySaver(false), now),
            None,
            "baseline"
        );
        assert_eq!(watch.saver(Saver::EnergySaver(false), now), None);
        let on = Battery::Saver {
            on: true,
            percent: Some(60),
        };
        assert_eq!(watch.saver(Saver::EnergySaver(true), now), Some(on));
        assert_eq!(
            watch.saver(Saver::EnergySaver(true), now),
            None,
            "standard to high savings"
        );
        assert_eq!(
            watch.saver(Saver::EnergySaver(false), now + MERGE),
            Some(Battery::Saver {
                on: false,
                percent: Some(60)
            })
        );
    }

    #[test]
    fn energy_saver_outranks_battery_saver_once_heard() {
        let now = Instant::now();
        let mut watch = BatteryWatch::default();
        assert_eq!(watch.saver(Saver::BatterySaver(false), now), None);
        assert_eq!(
            watch.saver(Saver::EnergySaver(true), now),
            None,
            "Energy Saver's first reading is a baseline too"
        );
        assert_eq!(watch.saver(Saver::BatterySaver(true), now), None);
        assert_eq!(
            watch.saver(Saver::EnergySaver(false), now),
            Some(Battery::Saver {
                on: false,
                percent: None
            })
        );

        let mut older = BatteryWatch::default();
        older.saver(Saver::BatterySaver(false), now);
        assert_eq!(
            older.saver(Saver::BatterySaver(true), now),
            Some(Battery::Saver {
                on: true,
                percent: None
            }),
            "without Energy Saver, Battery Saver speaks"
        );
    }

    #[test]
    fn saver_coming_on_with_a_low_battery_is_one_hud_in_either_order() {
        let now = Instant::now();
        let soon = now + Duration::from_millis(200);

        let mut low_first = BatteryWatch::default();
        low_first.read(on_battery(20), now);
        low_first.saver(Saver::EnergySaver(false), now);
        assert_eq!(low_first.read(on_battery(19), now), Some(low(19, false)));
        assert_eq!(
            low_first.saver(Saver::EnergySaver(true), soon),
            Some(low(19, true))
        );

        let mut saver_first = BatteryWatch::default();
        saver_first.read(on_battery(20), now);
        saver_first.saver(Saver::EnergySaver(false), now);
        assert_eq!(
            saver_first.saver(Saver::EnergySaver(true), now),
            Some(Battery::Saver {
                on: true,
                percent: Some(20)
            })
        );
        assert_eq!(saver_first.read(on_battery(19), soon), Some(low(19, true)));

        let mut apart = BatteryWatch::default();
        apart.read(on_battery(20), now);
        apart.saver(Saver::EnergySaver(false), now);
        apart.read(on_battery(19), now);
        assert_eq!(
            apart.saver(Saver::EnergySaver(true), now + MERGE),
            Some(Battery::Saver {
                on: true,
                percent: Some(19)
            }),
            "a second apart, they are two"
        );
    }

    #[test]
    fn saver_turning_off_as_the_charger_goes_in_leaves_the_charging_hud() {
        let now = Instant::now();
        let mut watch = BatteryWatch::default();
        watch.read(on_battery(15), now);
        watch.saver(Saver::EnergySaver(true), now);
        assert_eq!(
            watch.read(
                Power {
                    percent: 15,
                    plugged: true
                },
                now
            ),
            Some(Battery::Charging(15))
        );
        assert_eq!(watch.saver(Saver::EnergySaver(false), now), None);
    }
}
