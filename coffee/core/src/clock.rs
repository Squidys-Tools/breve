//! What time it is. The system says it once, and the passing of time does the rest.

use std::time::Instant;

use jiff::Zoned;

#[derive(Default)]
pub struct Clock(Option<(Zoned, Instant)>);

impl Clock {
    pub(crate) fn set(&mut self, time: Zoned, now: Instant) {
        self.0 = Some((time, now));
    }

    pub fn time(&self, now: Instant) -> Option<Zoned> {
        let (time, at) = self.0.as_ref()?;
        Some(time.saturating_add(now.saturating_duration_since(*at)))
    }

    /// Unix seconds, or 0 before it was told.
    pub fn seconds(&self, now: Instant) -> u64 {
        self.time(now).map_or(0, |time| seconds(&time))
    }

    /// When today began.
    pub fn midnight(&self, now: Instant) -> u64 {
        let start = self.time(now).and_then(|time| time.start_of_day().ok());
        start.map_or(0, |time| seconds(&time))
    }

    /// The moment the clock will read `at`, Unix seconds.
    pub(crate) fn when(&self, at: u64, now: Instant) -> Option<Instant> {
        self.0.as_ref()?;
        let wait = at.saturating_sub(self.seconds(now));
        now.checked_add(std::time::Duration::from_secs(wait))
    }
}

fn seconds(time: &Zoned) -> u64 {
    u64::try_from(time.timestamp().as_second()).unwrap_or(0)
}
