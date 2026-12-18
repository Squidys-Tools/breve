//! The open notch's pages, after Droppy's: Home (Now Playing), the ledge, the kits and the
//! settings, one at a time, switched by the capsule under the notch or by a sideways swipe.

use std::time::{Duration, Instant};

/// In the order the capsule shows them, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Ledge,
    Kits,
    Settings,
}

impl Page {
    pub const ALL: [Page; 4] = [Page::Home, Page::Ledge, Page::Kits, Page::Settings];

    pub fn index(self) -> usize {
        match self {
            Page::Home => 0,
            Page::Ledge => 1,
            Page::Kits => 2,
            Page::Settings => 3,
        }
    }

    /// The page `by` places along, if there is one.
    pub fn step(self, by: Step) -> Option<Page> {
        let to = match by {
            Step::Back => self.index().checked_sub(1)?,
            Step::On => self.index() + 1,
        };
        Page::ALL.get(to).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// To the page on the left.
    Back,
    /// To the page on the right.
    On,
}

/// How far a swipe travels sideways before it turns the page.
const TRAVEL: f32 = 30.0;
/// A swipe is mostly sideways: this much more across than down.
const SIDEWAYS: f32 = 1.5;
/// A pause this long between scroll events ends a swipe.
const QUIET: Duration = Duration::from_millis(250);

/// Turns a stream of scroll deltas into page turns: one per swipe, however long it runs, so a
/// flick turns one page and a long swipe doesn't run on through the next.
#[derive(Clone, Copy, Debug, Default)]
pub struct Swipe {
    travel: f32,
    last: Option<Instant>,
    turned: bool,
}

impl Swipe {
    /// A scroll of `dx`, `dy` (logical pixels, GPUI's sign: negative `dx` moves the content left,
    /// so the page on the right comes in).
    pub fn scroll(&mut self, dx: f32, dy: f32, now: Instant) -> Option<Step> {
        self.carry_on(now);
        if self.turned || dx.abs() <= SIDEWAYS * dy.abs() {
            return None;
        }
        self.travel += dx;
        if self.travel.abs() < TRAVEL {
            return None;
        }
        self.turn()
    }

    /// A mouse wheel's notch of `delta`: it turns at once, unless this swipe already has.
    pub fn notch(&mut self, delta: f32, now: Instant) -> Option<Step> {
        self.carry_on(now);
        if self.turned || delta == 0.0 {
            return None;
        }
        self.travel = delta;
        self.turn()
    }

    /// This swipe has turned a page and is still going at `now`.
    pub fn turned(&self, now: Instant) -> bool {
        self.turned && !self.paused(now)
    }

    fn paused(&self, now: Instant) -> bool {
        self.last
            .is_none_or(|last| now.saturating_duration_since(last) > QUIET)
    }

    /// A scroll at `now`: after a pause, it starts a new swipe.
    fn carry_on(&mut self, now: Instant) {
        if self.paused(now) {
            *self = Swipe::default();
        }
        self.last = Some(now);
    }

    fn turn(&mut self) -> Option<Step> {
        self.turned = true;
        Some(if self.travel < 0.0 {
            Step::On
        } else {
            Step::Back
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_step_within_the_ends() {
        assert_eq!(Page::Home.step(Step::On), Some(Page::Ledge));
        assert_eq!(Page::Ledge.step(Step::Back), Some(Page::Home));
        assert_eq!(Page::Ledge.step(Step::On), Some(Page::Kits));
        assert_eq!(Page::Kits.step(Step::On), Some(Page::Settings));
        assert_eq!(Page::Settings.step(Step::Back), Some(Page::Kits));
        assert_eq!(Page::Home.step(Step::Back), None);
        assert_eq!(Page::Settings.step(Step::On), None);
    }

    #[test]
    fn a_swipe_turns_one_page_however_long_it_runs() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut swipe = Swipe::default();
        assert_eq!(swipe.scroll(-20.0, 0.0, at(0)), None, "not far enough yet");
        assert_eq!(swipe.scroll(-20.0, 0.0, at(16)), Some(Step::On));
        assert_eq!(swipe.scroll(-200.0, 0.0, at(32)), None, "the same swipe");
        assert_eq!(
            swipe.scroll(-200.0, 0.0, at(200)),
            None,
            "still the same swipe"
        );
        assert_eq!(
            swipe.scroll(60.0, 0.0, at(500)),
            Some(Step::Back),
            "after a pause, a new swipe"
        );
    }

    #[test]
    fn a_flick_turns_at_once_and_scrolling_down_never_does() {
        let now = Instant::now();
        assert_eq!(Swipe::default().scroll(-60.0, 0.0, now), Some(Step::On));
        let mut swipe = Swipe::default();
        for _ in 0..10 {
            assert_eq!(swipe.scroll(-20.0, 40.0, now), None, "mostly down");
        }
    }
}
