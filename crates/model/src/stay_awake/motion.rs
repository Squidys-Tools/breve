//! The Stay Awake card's motion: scrolling turned into places on the wheel, the wheel easing into
//! place after a turn, and the card changing between its off and on looks.

use std::time::{Duration, Instant};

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

/// How long the wheel takes to settle after a turn.
pub const TURN: Duration = Duration::from_millis(280);

/// The wheel's motion: after a turn the rows start where they were and ease into place. A turn
/// while one is still moving starts from wherever the rows are, so quick scrolls flow together.
#[derive(Debug, Default)]
pub struct Turning {
    /// How far, in rows, the rows sat from their place when the turn began.
    from: f32,
    started: Option<Instant>,
    /// Bumped on every turn, so each one is a fresh animation.
    count: u64,
}

impl Turning {
    /// The rows were moved `by` places along the wheel at `now`.
    pub fn turn(&mut self, by: i32, now: Instant) {
        self.from = self.offset(now) + by as f32;
        self.started = Some(now);
        self.count += 1;
    }

    /// How far, in rows down the wheel, the rows are from their place: easing out from `from`
    /// to nothing over [`TURN`].
    pub fn offset(&self, now: Instant) -> f32 {
        let Some(started) = self.started else {
            return 0.0;
        };
        let t = now.saturating_duration_since(started).as_secs_f32() / TURN.as_secs_f32();
        if t >= 1.0 {
            return 0.0;
        }
        self.from * (1.0 - t).powi(3)
    }

    /// The turn under way, by its count, while the rows are still moving.
    pub fn moving(&self, now: Instant) -> Option<u64> {
        (self.offset(now) != 0.0).then_some(self.count)
    }
}

/// How long the card takes to change between off and on.
pub const SWITCH: Duration = Duration::from_millis(380);

/// The card's change between its off and on looks, easing out. Switching back before it is done
/// starts from wherever the change had got to.
#[derive(Debug, Default)]
pub struct Switching {
    /// How far along the change began, from 0 to 1.
    from: f32,
    started: Option<Instant>,
    /// Bumped on every switch, so each one is a fresh animation.
    count: u64,
}

impl Switching {
    pub fn switch(&mut self, now: Instant) {
        self.from = 1.0 - self.progress(now);
        self.started = Some(now);
        self.count += 1;
    }

    /// How far along the latest change is: 0 showing the side it left, 1 the side it went to.
    pub fn progress(&self, now: Instant) -> f32 {
        let Some(started) = self.started else {
            return 1.0;
        };
        let t = now.saturating_duration_since(started).as_secs_f32() / SWITCH.as_secs_f32();
        if t >= 1.0 {
            return 1.0;
        }
        self.from + (1.0 - self.from) * (1.0 - (1.0 - t).powi(3))
    }

    /// The change under way, by its count, until it is done.
    pub fn moving(&self, now: Instant) -> Option<u64> {
        (self.progress(now) < 1.0).then_some(self.count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_turn_eases_into_place_and_a_second_one_carries_on() {
        let t = Instant::now();
        let mut turning = Turning::default();
        assert_eq!(turning.offset(t), 0.0);
        assert_eq!(turning.moving(t), None);
        turning.turn(1, t);
        assert_eq!(turning.offset(t), 1.0, "the rows start where they were");
        let half = turning.offset(t + TURN / 2);
        assert!(0.0 < half && half < 0.5, "and ease out: {half}");
        assert_eq!(turning.moving(t + TURN / 2), Some(1));
        let mid = t + TURN / 4;
        let before = turning.offset(mid);
        turning.turn(1, mid);
        assert_eq!(turning.offset(mid), before + 1.0, "no jump");
        assert_eq!(turning.moving(mid), Some(2));
        assert_eq!(turning.offset(mid + TURN), 0.0);
        assert_eq!(turning.moving(mid + TURN), None);
    }

    #[test]
    fn a_switch_eases_over_and_turning_back_carries_on() {
        let t = Instant::now();
        let mut switching = Switching::default();
        assert_eq!(switching.progress(t), 1.0, "settled from the start");
        assert_eq!(switching.moving(t), None);
        switching.switch(t);
        assert_eq!(switching.progress(t), 0.0);
        let mid = t + SWITCH / 2;
        let along = switching.progress(mid);
        assert!(0.5 < along && along < 1.0, "eases out: {along}");
        assert_eq!(switching.moving(mid), Some(1));
        switching.switch(mid);
        assert!(
            (switching.progress(mid) - (1.0 - along)).abs() < 1e-6,
            "no jump"
        );
        assert_eq!(switching.progress(mid + SWITCH), 1.0);
        assert_eq!(switching.moving(mid + SWITCH), None);
    }
}
