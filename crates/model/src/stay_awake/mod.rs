//! Stay Awake's rules: keep the computer and its display awake until switched off, or for a length
//! picked on a wheel in steps of ten minutes. Changing the length while awake starts it over. A
//! timed stay can be paused, keeping its time left while the computer may sleep.

mod motion;

use std::time::{Duration, Instant};

pub use motion::{SWITCH, Switching, TURN, Turning, Wheel};

const STEP_MINUTES: u32 = 10;
const MAX_MINUTES: u32 = 5 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    UntilOff,
    Minutes(u32),
}

impl Default for Length {
    fn default() -> Self {
        Length::Minutes(60)
    }
}

impl Length {
    /// Its place on the wheel: until off at the top, then every step down to the longest.
    fn index(self) -> u32 {
        match self {
            Length::UntilOff => 0,
            Length::Minutes(minutes) => minutes / STEP_MINUTES,
        }
    }

    fn at(index: u32) -> Self {
        match index {
            0 => Length::UntilOff,
            index => Length::Minutes(index * STEP_MINUTES),
        }
    }

    /// `by` places along the wheel, if there is one there.
    pub fn step(self, by: i32) -> Option<Self> {
        let index = self.index().checked_add_signed(by)?;
        (index <= MAX_MINUTES / STEP_MINUTES).then(|| Length::at(index))
    }

    pub fn label(self) -> String {
        match self {
            Length::UntilOff => "∞".to_owned(),
            Length::Minutes(minutes) if minutes < 60 => format!("{minutes} min"),
            Length::Minutes(minutes) if minutes % 60 == 0 => format!("{} hr", minutes / 60),
            Length::Minutes(minutes) => format!("{}h {}m", minutes / 60, minutes % 60),
        }
    }

    fn duration(self) -> Option<Duration> {
        match self {
            Length::UntilOff => None,
            Length::Minutes(minutes) => Some(Duration::from_secs(u64::from(minutes) * 60)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Awake {
    #[default]
    Off,
    /// `ends` is `None` until switched off.
    On { ends: Option<Instant> },
    /// A timed stay put aside with `left` to go; asleep is allowed meanwhile.
    Paused { left: Duration },
}

#[derive(Debug, Default)]
pub struct StayAwake {
    length: Length,
    awake: Awake,
}

impl StayAwake {
    pub fn length(&self) -> Length {
        self.length
    }

    pub fn awake(&self) -> Awake {
        self.awake
    }

    /// Keeping the computer awake: on, and not paused.
    pub fn is_on(&self) -> bool {
        match self.awake {
            Awake::On { .. } => true,
            Awake::Off | Awake::Paused { .. } => false,
        }
    }

    /// On for the chosen length from `now`, if off.
    pub fn start(&mut self, now: Instant) {
        match self.awake {
            Awake::Off => self.awake = self.from(now),
            Awake::On { .. } | Awake::Paused { .. } => {}
        }
    }

    /// Put a timed stay aside with its time left; one until switched off has nothing to keep.
    pub fn pause(&mut self, now: Instant) {
        if let Awake::On { ends: Some(ends) } = self.awake {
            self.awake = Awake::Paused {
                left: ends.saturating_duration_since(now),
            };
        }
    }

    /// Carry on a paused stay from `now` with the time it had left.
    pub fn resume(&mut self, now: Instant) {
        if let Awake::Paused { left } = self.awake {
            self.awake = Awake::On {
                ends: Some(now + left),
            };
        }
    }

    pub fn stop(&mut self) {
        self.awake = Awake::Off;
    }

    /// Turn the wheel `by` places, as far as it goes; while on the new length starts from `now`.
    /// True if the length changed.
    pub fn step(&mut self, by: i32, now: Instant) -> bool {
        let Some(length) = self.length.step(by) else {
            return false;
        };
        self.length = length;
        if self.is_on() {
            self.awake = self.from(now);
        }
        true
    }

    fn from(&self, now: Instant) -> Awake {
        Awake::On {
            ends: self.length.duration().map(|length| now + length),
        }
    }

    /// The time left of a timed stay, running or paused.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        match self.awake {
            Awake::On { ends: Some(ends) } => Some(ends.saturating_duration_since(now)),
            Awake::Paused { left } => Some(left),
            Awake::On { ends: None } | Awake::Off => None,
        }
    }

    /// How many of the ring's `ticks` are lit: all while on until switched off, none while off,
    /// and for a timed stay its share of the time left. A tick goes out only once its share is
    /// gone, so the last one lasts to the end. A paused stay keeps the ticks it had.
    pub fn lit(&self, now: Instant, ticks: usize) -> usize {
        match (self.awake, self.length.duration()) {
            (Awake::Off, _) => 0,
            (Awake::On { ends: None }, _) | (Awake::On { .. } | Awake::Paused { .. }, None) => {
                ticks
            }
            (Awake::On { ends: Some(_) } | Awake::Paused { .. }, Some(full)) => {
                let left = self.remaining(now).unwrap_or_default();
                let share = left.as_secs_f64() / full.as_secs_f64();
                ((share * ticks as f64).ceil() as usize).min(ticks)
            }
        }
    }

    /// How long until the running countdown next reads a new second.
    pub fn until_next_second(&self, now: Instant) -> Option<Duration> {
        let Awake::On { ends: Some(ends) } = self.awake else {
            return None;
        };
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

    /// Switch off a timed stay whose time is up; true if it did.
    pub fn finish(&mut self, now: Instant) -> bool {
        let Awake::On { ends: Some(ends) } = self.awake else {
            return false;
        };
        if now < ends {
            return false;
        }
        self.awake = Awake::Off;
        true
    }
}

/// `h:mm:ss`, or `mm:ss` under an hour, counting a started second as whole.
pub fn clock(left: Duration) -> String {
    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes:02}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);
    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn until_off_stays_on_until_stopped() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        stay.step(-6, t);
        assert_eq!(stay.length(), Length::UntilOff);
        stay.start(t);
        assert_eq!(stay.awake(), Awake::On { ends: None });
        assert_eq!(stay.remaining(t), None);
        assert_eq!(stay.until_next_second(t), None, "nothing to redraw");
        assert_eq!(stay.lit(t, 60), 60);
        assert!(!stay.finish(t + Duration::from_secs(1 << 30)));
        stay.stop();
        assert_eq!(stay.awake(), Awake::Off);
        assert_eq!(stay.lit(t, 60), 0);
    }

    #[test]
    fn a_timed_stay_counts_down_and_switches_off() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        assert_eq!(stay.length(), Length::Minutes(60));
        stay.start(t);
        assert_eq!(clock(stay.remaining(t).unwrap()), "1:00:00");
        assert_eq!(clock(stay.remaining(t + SECOND).unwrap()), "59:59");
        let ends = t + 60 * MINUTE;
        assert!(!stay.finish(ends - Duration::from_millis(1)));
        assert!(stay.finish(ends));
        assert_eq!(stay.awake(), Awake::Off);
        assert_eq!(stay.length(), Length::Minutes(60), "the length is kept");
        assert!(!stay.finish(ends));
    }

    #[test]
    fn a_pause_keeps_the_time_left_and_lets_go() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        stay.pause(t);
        assert_eq!(stay.awake(), Awake::Off, "nothing to pause");
        stay.start(t);
        let paused = t + 18 * MINUTE;
        stay.pause(paused);
        assert_eq!(stay.awake(), Awake::Paused { left: 42 * MINUTE });
        assert!(!stay.is_on(), "the computer may sleep");
        let later = paused + 60 * MINUTE;
        assert_eq!(stay.remaining(later), Some(42 * MINUTE));
        assert_eq!(stay.lit(later, 60), 42);
        assert_eq!(stay.until_next_second(later), None, "a still clock");
        assert!(!stay.finish(later));
        stay.start(later);
        assert_eq!(stay.awake(), Awake::Paused { left: 42 * MINUTE });
        stay.resume(later);
        assert_eq!(
            stay.awake(),
            Awake::On {
                ends: Some(later + 42 * MINUTE)
            }
        );
        stay.pause(later);
        stay.stop();
        assert_eq!(stay.awake(), Awake::Off);
        stay.step(-6, later);
        stay.start(later);
        stay.pause(later);
        assert_eq!(
            stay.awake(),
            Awake::On { ends: None },
            "until off has no time to keep"
        );
    }

    #[test]
    fn the_wheel_steps_by_ten_minutes_between_its_ends() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        assert!(stay.step(1, t));
        assert_eq!(stay.length(), Length::Minutes(70));
        assert!(stay.step(-7, t));
        assert_eq!(stay.length(), Length::UntilOff);
        assert!(!stay.step(-1, t), "until off is the top");
        assert!(stay.step(1, t));
        assert_eq!(stay.length(), Length::Minutes(10));
        assert!(!stay.step(100, t), "past the end stays put");
        assert!(stay.step(29, t));
        assert_eq!(stay.length(), Length::Minutes(300));
        assert!(!stay.step(1, t));
    }

    #[test]
    fn stepping_while_awake_starts_over() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        stay.start(t);
        let later = t + 10 * MINUTE;
        stay.step(1, later);
        assert_eq!(
            stay.awake(),
            Awake::On {
                ends: Some(later + 70 * MINUTE)
            }
        );
        stay.step(-7, later);
        assert_eq!(stay.awake(), Awake::On { ends: None });
    }

    #[test]
    fn ticks_go_out_as_the_time_runs_down() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        assert_eq!(stay.lit(t, 60), 0);
        stay.start(t);
        assert_eq!(stay.lit(t, 60), 60);
        assert_eq!(
            stay.lit(t + SECOND, 60),
            60,
            "a tick lasts its whole minute"
        );
        assert_eq!(stay.lit(t + MINUTE, 60), 59);
        assert_eq!(stay.lit(t + 42 * MINUTE + SECOND, 60), 18);
        assert_eq!(stay.lit(t + 60 * MINUTE - SECOND, 60), 1);
        assert_eq!(stay.lit(t + 60 * MINUTE, 60), 0);
    }

    #[test]
    fn the_redraw_lands_on_the_next_second() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        assert_eq!(stay.until_next_second(t), None);
        stay.start(t);
        assert_eq!(stay.until_next_second(t), Some(SECOND));
        let at = t + Duration::from_millis(300);
        assert_eq!(stay.until_next_second(at), Some(Duration::from_millis(700)));
        assert_eq!(stay.until_next_second(t + 60 * MINUTE), None);
    }

    #[test]
    fn labels_and_clock() {
        let labels: Vec<_> = [0, 1, 5, 6, 7, 12]
            .map(|steps| Length::UntilOff.step(steps).unwrap().label())
            .into();
        assert_eq!(labels, ["∞", "10 min", "50 min", "1 hr", "1h 10m", "2 hr"]);
        assert_eq!(clock(Duration::from_secs(7200)), "2:00:00");
        assert_eq!(clock(Duration::from_millis(3_599_001)), "1:00:00");
        assert_eq!(clock(Duration::from_secs(3599)), "59:59");
        assert_eq!(clock(Duration::ZERO), "00:00");
    }
}
