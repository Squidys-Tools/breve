//! The lock screen's password prompt: what typing does, what a wrong password costs, and when the
//! field puts itself away. The screen shows the clock and the player until a key is pressed.

use std::time::{Duration, Instant};

use zeroize::{Zeroize, Zeroizing};

use crate::calendar::{Date, Weekday};

/// Longest password kept; more keys are ignored rather than grown without bound.
const MAX_LENGTH: usize = 256;
/// How long an untouched field stays up before it is cleared and put away.
const IDLE: Duration = Duration::from_secs(20);
/// How long the field shows a refusal before it takes keys again.
const REFUSED: Duration = Duration::from_millis(900);
/// Failures that cost nothing extra; PAM's own delay is the cost of these.
const FREE_FAILURES: u32 = 3;
const LOCKOUT_STEP: Duration = Duration::from_secs(5);
const LOCKOUT_MAX: Duration = Duration::from_secs(30);

/// A password, overwritten in memory when dropped.
pub type Password = Zeroizing<String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    Enter,
    Escape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// No field: the clock and the player alone.
    Resting,
    Typing,
    /// The password is with PAM.
    Checking,
    /// Refused, until the instant given.
    Refused {
        until: Instant,
    },
}

/// What the caller does after feeding the prompt.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Nothing,
    /// What shows changed.
    Redraw,
    /// Hand this password to PAM, then answer with [`Prompt::verdict`].
    Check(Password),
}

#[derive(Debug)]
pub struct Prompt {
    /// Never grown past what it starts with, which would leave a copy behind, and wiped when let go.
    password: Password,
    phase: Phase,
    failures: u32,
    last_key: Option<Instant>,
}

impl Default for Prompt {
    fn default() -> Self {
        Self::new()
    }
}

impl Prompt {
    pub fn new() -> Self {
        Self {
            password: empty_password(),
            phase: Phase::Resting,
            failures: 0,
            last_key: None,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// How many dots the field shows.
    pub fn dots(&self) -> usize {
        self.password.chars().count()
    }

    /// A key reached the screen. The first key of a resting screen starts the password with it, so
    /// typing needs no click.
    pub fn key(&mut self, key: Key, now: Instant) -> Effect {
        match self.phase {
            Phase::Checking => return Effect::Nothing,
            // A refusal with no wait behind it gives way to the next try, so fast typing isn't lost.
            Phase::Refused { .. } if lockout(self.failures) > Duration::ZERO => {
                return Effect::Nothing;
            }
            Phase::Refused { .. } | Phase::Resting => self.phase = Phase::Typing,
            Phase::Typing => {}
        }
        self.last_key = Some(now);
        match key {
            Key::Char(c) if !c.is_control() => {
                if self.dots() < MAX_LENGTH {
                    self.password.push(c);
                }
            }
            Key::Char(_) => {}
            Key::Backspace => {
                self.password.pop();
            }
            Key::Escape => self.clear(),
            Key::Enter if self.password.is_empty() => {}
            Key::Enter => {
                self.phase = Phase::Checking;
                return Effect::Check(std::mem::replace(&mut self.password, empty_password()));
            }
        }
        Effect::Redraw
    }

    /// A click, which brings the field up as a key does.
    pub fn wake(&mut self, now: Instant) -> Effect {
        match self.phase {
            Phase::Resting => {
                self.phase = Phase::Typing;
                self.last_key = Some(now);
                Effect::Redraw
            }
            Phase::Typing | Phase::Checking | Phase::Refused { .. } => Effect::Nothing,
        }
    }

    /// PAM's answer. A wrong password shows a refusal, then waits out a lockout once failures pile
    /// up; the right one needs nothing here, the caller unlocks.
    pub fn verdict(&mut self, accepted: bool, now: Instant) -> Effect {
        if self.phase != Phase::Checking {
            return Effect::Nothing;
        }
        if accepted {
            self.failures = 0;
            self.phase = Phase::Resting;
            return Effect::Redraw;
        }
        self.failures += 1;
        let until = now + REFUSED.max(lockout(self.failures));
        self.phase = Phase::Refused { until };
        Effect::Redraw
    }

    /// When the prompt next changes by itself, if it will.
    pub fn deadline(&self) -> Option<Instant> {
        match self.phase {
            Phase::Resting | Phase::Checking => None,
            Phase::Typing => self.last_key.map(|at| at + IDLE),
            Phase::Refused { until } => Some(until),
        }
    }

    /// Time passed: a refusal ends, or an untouched field is put away.
    pub fn tick(&mut self, now: Instant) -> Effect {
        if self.deadline().is_none_or(|due| now < due) {
            return Effect::Nothing;
        }
        self.clear();
        Effect::Redraw
    }

    fn clear(&mut self) {
        self.password.zeroize();
        self.phase = Phase::Resting;
        self.last_key = None;
    }

    /// How long a wrong password still keeps keys out, for the field to say.
    pub fn lockout_left(&self, now: Instant) -> Option<Duration> {
        match self.phase {
            Phase::Refused { until } if lockout(self.failures) > Duration::ZERO => {
                Some(until.saturating_duration_since(now))
            }
            Phase::Resting | Phase::Typing | Phase::Checking | Phase::Refused { .. } => None,
        }
    }
}

fn empty_password() -> Password {
    Zeroizing::new(String::with_capacity(MAX_LENGTH * char::MAX_LEN_UTF8))
}

/// `15:42`, as the clock reads.
pub fn time_line(hour: u8, minute: u8) -> String {
    format!("{hour:02}:{minute:02}")
}

/// `Tuesday, December 15`.
pub fn date_line(date: Date) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let weekday = match date.weekday() {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    };
    let month = MONTHS
        .get(usize::from(date.month).wrapping_sub(1))
        .copied()
        .unwrap_or_default();
    format!("{weekday}, {month} {}", date.day)
}

/// The wait after the `failures`-th wrong password in a row.
fn lockout(failures: u32) -> Duration {
    let Some(over) = failures.checked_sub(FREE_FAILURES) else {
        return Duration::ZERO;
    };
    LOCKOUT_STEP
        .saturating_mul(1 << over.min(4))
        .min(LOCKOUT_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_in(prompt: &mut Prompt, text: &str, now: Instant) {
        for c in text.chars() {
            prompt.key(Key::Char(c), now);
        }
    }

    #[test]
    fn the_first_key_starts_the_password() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        assert_eq!(prompt.key(Key::Char('h'), now), Effect::Redraw);
        assert_eq!(prompt.phase(), Phase::Typing);
        type_in(&mut prompt, "unter2", now);
        assert_eq!(prompt.dots(), 7);
        prompt.key(Key::Backspace, now);
        assert_eq!(prompt.dots(), 6);
        assert_eq!(
            prompt.key(Key::Enter, now),
            Effect::Check("hunter".to_owned().into())
        );
        assert_eq!(prompt.phase(), Phase::Checking);
        assert_eq!(prompt.dots(), 0);
    }

    #[test]
    fn enter_on_an_empty_field_checks_nothing() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        assert_eq!(prompt.key(Key::Enter, now), Effect::Redraw);
        assert_eq!(prompt.phase(), Phase::Typing);
    }

    #[test]
    fn escape_and_control_characters() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        type_in(&mut prompt, "ab\u{7f}\n", now);
        assert_eq!(prompt.dots(), 2);
        prompt.key(Key::Escape, now);
        assert_eq!(prompt.phase(), Phase::Resting);
        assert_eq!(prompt.dots(), 0);
    }

    #[test]
    fn keys_wait_while_pam_checks_and_while_a_lockout_runs() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        type_in(&mut prompt, "x", now);
        prompt.key(Key::Enter, now);
        assert_eq!(prompt.key(Key::Char('y'), now), Effect::Nothing);
        prompt.verdict(false, now);
        // The first refusals cost nothing: the next key is the next try.
        assert_eq!(prompt.key(Key::Char('y'), now), Effect::Redraw);
        assert_eq!(prompt.phase(), Phase::Typing);
        assert_eq!(prompt.dots(), 1);
        for _ in 0..3 {
            prompt.key(Key::Char('y'), now);
            prompt.key(Key::Enter, now);
            prompt.verdict(false, now);
        }
        assert_eq!(prompt.key(Key::Char('z'), now), Effect::Nothing);
        assert_eq!(prompt.dots(), 0);
    }

    #[test]
    fn a_refusal_ends_by_itself_and_the_field_is_put_away() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        type_in(&mut prompt, "x", now);
        prompt.key(Key::Enter, now);
        prompt.verdict(false, now);
        let due = prompt.deadline().expect("a refusal has an end");
        assert_eq!(prompt.tick(due - Duration::from_millis(1)), Effect::Nothing);
        assert_eq!(prompt.tick(due), Effect::Redraw);
        assert_eq!(prompt.phase(), Phase::Resting);
        assert_eq!(prompt.key(Key::Char('z'), due), Effect::Redraw);
    }

    #[test]
    fn failures_past_the_free_ones_cost_a_growing_wait() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        let mut waits = Vec::new();
        for _ in 0..8 {
            type_in(&mut prompt, "x", now);
            prompt.key(Key::Enter, now);
            prompt.verdict(false, now);
            waits.push(prompt.lockout_left(now));
            prompt.tick(prompt.deadline().expect("refused"));
        }
        let secs = |s| Some(Duration::from_secs(s));
        assert_eq!(
            waits,
            [
                None,
                None,
                secs(5),
                secs(10),
                secs(20),
                secs(30),
                secs(30),
                secs(30)
            ]
        );
    }

    #[test]
    fn the_right_password_forgets_the_failures() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        for _ in 0..4 {
            type_in(&mut prompt, "x", now);
            prompt.key(Key::Enter, now);
            prompt.verdict(false, now);
            prompt.tick(prompt.deadline().expect("refused"));
        }
        type_in(&mut prompt, "x", now);
        prompt.key(Key::Enter, now);
        prompt.verdict(true, now);
        type_in(&mut prompt, "x", now);
        prompt.key(Key::Enter, now);
        prompt.verdict(false, now);
        assert_eq!(prompt.lockout_left(now), None);
    }

    #[test]
    fn an_untouched_field_is_cleared() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        type_in(&mut prompt, "abc", now);
        let due = prompt.deadline().expect("typing times out");
        assert_eq!(due, now + IDLE);
        assert_eq!(prompt.tick(due), Effect::Redraw);
        assert_eq!(prompt.dots(), 0);
        assert_eq!(prompt.deadline(), None);
    }

    #[test]
    fn the_clock_and_the_date_read_plainly() {
        assert_eq!(time_line(7, 5), "07:05");
        assert_eq!(date_line(Date::new(2026, 12, 15)), "Tuesday, December 15");
        assert_eq!(date_line(Date::new(2027, 1, 1)), "Friday, January 1");
    }

    #[test]
    fn a_click_wakes_a_resting_screen_only() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        assert_eq!(prompt.wake(now), Effect::Redraw);
        assert_eq!(prompt.wake(now), Effect::Nothing);
        assert_eq!(prompt.deadline(), Some(now + IDLE));
    }

    #[test]
    fn a_password_has_a_limit() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        type_in(&mut prompt, &"a".repeat(MAX_LENGTH + 40), now);
        assert_eq!(prompt.dots(), MAX_LENGTH);
    }

    #[test]
    fn a_password_never_moves_as_it_grows() {
        let now = Instant::now();
        let mut prompt = Prompt::new();
        let start = prompt.password.as_ptr();
        type_in(&mut prompt, &"\u{1F511}".repeat(MAX_LENGTH), now);
        assert_eq!(prompt.password.as_ptr(), start, "a copy was left behind");
    }
}
