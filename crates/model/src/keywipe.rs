//! Keywipe's rules, after Droppy's KeyWipe: lock the keyboard (and the pointer) for a few minutes
//! so the keys can be wiped without typing anything. It ends when the time is up, or when Escape is
//! pressed five times, each press soon after the one before.

use std::time::{Duration, Instant};

/// Escape presses that end a wipe early.
pub const ESCAPES: u8 = 5;
/// The longest a press may come after the one before it, or the count starts over.
const PATIENCE: Duration = Duration::from_millis(1500);
const LEAST: u32 = 1;
const MOST: u32 = 10;
const FIRST: u32 = 2;

/// Counts the Escape presses that unlock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Escapes {
    count: u8,
    last: Option<Instant>,
}

impl Escapes {
    /// An Escape pressed at `now`; the presses still to come, or none once it unlocks.
    pub fn press(&mut self, now: Instant) -> u8 {
        let patient =
            (self.last).is_some_and(|last| now.saturating_duration_since(last) <= PATIENCE);
        self.count = if patient { self.count + 1 } else { 1 };
        self.last = Some(now);
        ESCAPES.saturating_sub(self.count)
    }

    /// The presses still to come while a run of them is going on.
    pub fn left(&self, now: Instant) -> Option<u8> {
        let last = self.last?;
        (now.saturating_duration_since(last) <= PATIENCE)
            .then(|| ESCAPES.saturating_sub(self.count))
    }
}

/// How the lock stands: waiting, or locked until `ends`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wipe {
    Idle,
    Locked { ends: Instant, escapes: Escapes },
}

/// The minutes set, and the wipe under way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keywipe {
    minutes: u32,
    wipe: Wipe,
}

impl Default for Keywipe {
    fn default() -> Self {
        Keywipe {
            minutes: FIRST,
            wipe: Wipe::Idle,
        }
    }
}

impl Keywipe {
    pub fn minutes(&self) -> u32 {
        self.minutes
    }

    pub fn wipe(&self) -> Wipe {
        self.wipe
    }

    pub fn is_locked(&self) -> bool {
        match self.wipe {
            Wipe::Locked { .. } => true,
            Wipe::Idle => false,
        }
    }

    /// Whether `steps` more minutes can be set; a wipe under way keeps its length.
    pub fn can_adjust(&self, steps: i32) -> bool {
        !self.is_locked()
            && self
                .minutes
                .checked_add_signed(steps)
                .is_some_and(|minutes| (LEAST..=MOST).contains(&minutes))
    }

    pub fn adjust(&mut self, steps: i32) -> bool {
        let can = self.can_adjust(steps);
        if can {
            self.minutes = self.minutes.saturating_add_signed(steps);
        }
        can
    }

    pub fn start(&mut self, now: Instant) {
        if !self.is_locked() {
            let ends = now + Duration::from_secs(u64::from(self.minutes) * 60);
            self.wipe = Wipe::Locked {
                ends,
                escapes: Escapes::default(),
            };
        }
    }

    pub fn stop(&mut self) {
        self.wipe = Wipe::Idle;
    }

    /// Time left, zero when idle.
    pub fn remaining(&self, now: Instant) -> Duration {
        match self.wipe {
            Wipe::Locked { ends, .. } => ends.saturating_duration_since(now),
            Wipe::Idle => Duration::ZERO,
        }
    }

    /// An Escape was pressed at `now`: the presses still needed to unlock. Unlocks on the last.
    pub fn escape(&mut self, now: Instant) -> Option<u8> {
        let Wipe::Locked { escapes, .. } = &mut self.wipe else {
            return None;
        };
        let left = escapes.press(now);
        if left == 0 {
            self.stop();
        }
        Some(left)
    }

    /// The Escape presses still needed while a run of them is going on.
    pub fn escapes_left(&self, now: Instant) -> Option<u8> {
        match &self.wipe {
            Wipe::Locked { escapes, .. } => escapes.left(now),
            Wipe::Idle => None,
        }
    }

    /// Ends a wipe whose time is up; true if it did.
    pub fn finish(&mut self, now: Instant) -> bool {
        let up = self.is_locked() && self.remaining(now).is_zero();
        if up {
            self.stop();
        }
        up
    }

    /// How long until the countdown next reads a new second, while locked.
    pub fn until_next_second(&self, now: Instant) -> Option<Duration> {
        let left = self.remaining(now);
        if !self.is_locked() || left.is_zero() {
            return None;
        }
        let into = Duration::from_nanos(u64::from(left.subsec_nanos()));
        Some(if into.is_zero() {
            Duration::from_secs(1)
        } else {
            into
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(origin: Instant, seconds: f32) -> Instant {
        origin + Duration::from_secs_f32(seconds)
    }

    #[test]
    fn minutes_are_set_while_idle_within_their_range() {
        let mut keywipe = Keywipe::default();
        assert_eq!(keywipe.minutes(), 2);
        assert!(keywipe.adjust(-1));
        assert!(!keywipe.adjust(-1), "one minute is the least");
        assert!(keywipe.adjust(9));
        assert!(!keywipe.adjust(1), "ten minutes is the most");
        keywipe.start(Instant::now());
        assert!(!keywipe.adjust(-1), "a wipe under way keeps its length");
    }

    #[test]
    fn it_ends_when_the_time_is_up() {
        let origin = Instant::now();
        let mut keywipe = Keywipe::default();
        keywipe.start(origin);
        assert_eq!(
            keywipe.remaining(secs(origin, 30.0)),
            Duration::from_secs(90)
        );
        assert!(!keywipe.finish(secs(origin, 119.0)));
        assert!(keywipe.finish(secs(origin, 120.0)));
        assert!(!keywipe.is_locked());
        assert_eq!(keywipe.remaining(secs(origin, 130.0)), Duration::ZERO);
    }

    #[test]
    fn five_escapes_in_a_row_unlock() {
        let origin = Instant::now();
        let mut keywipe = Keywipe::default();
        keywipe.start(origin);
        let lefts: Vec<_> = (0..5)
            .map(|press| keywipe.escape(secs(origin, 1.0 + 0.5 * press as f32)))
            .collect();
        assert_eq!(lefts, [Some(4), Some(3), Some(2), Some(1), Some(0)]);
        assert!(!keywipe.is_locked());
    }

    #[test]
    fn a_pause_starts_the_escapes_over() {
        let origin = Instant::now();
        let mut keywipe = Keywipe::default();
        keywipe.start(origin);
        for press in 0..4 {
            keywipe.escape(secs(origin, 1.0 + 0.5 * press as f32));
        }
        assert_eq!(keywipe.escapes_left(secs(origin, 3.0)), Some(1));
        assert_eq!(keywipe.escapes_left(secs(origin, 4.5)), None);
        assert_eq!(keywipe.escape(secs(origin, 5.0)), Some(4));
        assert!(keywipe.is_locked());
    }

    #[test]
    fn escapes_do_nothing_while_idle() {
        assert_eq!(Keywipe::default().escape(Instant::now()), None);
    }
}
