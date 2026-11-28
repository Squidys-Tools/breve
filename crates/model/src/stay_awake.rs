//! Stay Awake's rules: keep the computer and its display awake until switched off, or for a length
//! picked on a wheel in steps of ten minutes. Changing the length while awake starts it over.

use std::time::{Duration, Instant};

const STEP_MINUTES: u32 = 10;
const MAX_MINUTES: u32 = 4 * 60;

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

    pub fn is_on(&self) -> bool {
        match self.awake {
            Awake::On { .. } => true,
            Awake::Off => false,
        }
    }

    /// On for the chosen length from `now`, or off.
    pub fn toggle(&mut self, now: Instant) {
        self.awake = match self.awake {
            Awake::Off => self.from(now),
            Awake::On { .. } => Awake::Off,
        };
    }

    pub fn stop(&mut self) {
        self.awake = Awake::Off;
    }

    /// Turn the wheel `by` places, as far as it goes; while awake the new length starts from
    /// `now`. True if the length changed.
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

    /// The time left of a timed stay.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        match self.awake {
            Awake::On { ends: Some(ends) } => Some(ends.saturating_duration_since(now)),
            Awake::On { ends: None } | Awake::Off => None,
        }
    }

    /// How many of the ring's `ticks` are lit: all while on until switched off, none while off,
    /// and for a timed stay its share of the time left. A tick goes out only once its share is
    /// gone, so the last one lasts to the end.
    pub fn lit(&self, now: Instant, ticks: usize) -> usize {
        match (self.awake, self.length.duration()) {
            (Awake::Off, _) => 0,
            (Awake::On { ends: None }, _) | (Awake::On { .. }, None) => ticks,
            (Awake::On { ends: Some(_) }, Some(full)) => {
                let left = self.remaining(now).unwrap_or_default();
                let share = left.as_secs_f64() / full.as_secs_f64();
                ((share * ticks as f64).ceil() as usize).min(ticks)
            }
        }
    }

    /// How long until the countdown next reads a new second.
    pub fn until_next_second(&self, now: Instant) -> Option<Duration> {
        let left = self.remaining(now)?;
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

/// Scrolling turned into whole places on the wheel: a mouse's notch is one, a touchpad's small
/// scrolls add up to one, and turning back starts the count again.
#[derive(Debug, Default)]
pub struct Wheel {
    carry: f32,
}

impl Wheel {
    /// `notches` scrolled, positive away from you; the places to move, positive down the wheel.
    pub fn scroll(&mut self, notches: f32) -> i32 {
        if self.carry * notches < 0.0 {
            self.carry = 0.0;
        }
        self.carry += notches;
        let whole = self.carry.trunc();
        self.carry -= whole;
        -(whole as i32)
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
    fn until_off_stays_on_until_toggled() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        stay.step(-6, t);
        assert_eq!(stay.length(), Length::UntilOff);
        stay.toggle(t);
        assert_eq!(stay.awake(), Awake::On { ends: None });
        assert_eq!(stay.remaining(t), None);
        assert_eq!(stay.until_next_second(t), None, "nothing to redraw");
        assert_eq!(stay.lit(t, 60), 60);
        assert!(!stay.finish(t + Duration::from_secs(1 << 30)));
        stay.toggle(t);
        assert_eq!(stay.awake(), Awake::Off);
        assert_eq!(stay.lit(t, 60), 0);
    }

    #[test]
    fn a_timed_stay_counts_down_and_switches_off() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        assert_eq!(stay.length(), Length::Minutes(60));
        stay.toggle(t);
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
        assert!(stay.step(23, t));
        assert_eq!(stay.length(), Length::Minutes(240));
        assert!(!stay.step(1, t));
    }

    #[test]
    fn stepping_while_awake_starts_over() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        stay.toggle(t);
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
        stay.toggle(t);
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
    fn scrolling_adds_up_to_whole_places() {
        let mut wheel = Wheel::default();
        assert_eq!(
            wheel.scroll(-1.0),
            1,
            "a notch towards you goes down the wheel"
        );
        assert_eq!(wheel.scroll(2.0), -2);
        assert_eq!(wheel.scroll(0.4), 0);
        assert_eq!(wheel.scroll(0.4), 0);
        assert_eq!(wheel.scroll(0.4), -1, "small scrolls add up");
        assert_eq!(wheel.scroll(-0.5), 0, "turning back starts over");
        assert_eq!(wheel.scroll(-0.5), 1);
    }

    #[test]
    fn the_redraw_lands_on_the_next_second() {
        let t = Instant::now();
        let mut stay = StayAwake::default();
        assert_eq!(stay.until_next_second(t), None);
        stay.toggle(t);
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
