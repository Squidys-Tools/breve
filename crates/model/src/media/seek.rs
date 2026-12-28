//! Seeking on the progress bar: it swells under the pointer, follows it while it is held, and
//! where it is let go is the place to play from. The app is asked once, at the end, so a drag
//! doesn't stutter through the song.

use std::time::Duration;

use super::Progress;
use crate::spring::{Spring, SpringConfig};

/// The springs run 0 to 100: their rest thresholds suit pixels, not shares.
const FULL: f32 = 100.0;

/// What the pointer does to the bar, at a share of its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Over(bool),
    Press(f32),
    Drag(f32),
    LetGo,
}

/// Where the pointer has the bar, and the length of the track it is for.
#[derive(Clone, Copy, Debug)]
struct Hold {
    at: f32,
    length: Duration,
    /// Let go: it stays there until the player hears that the app was asked.
    let_go: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Seek {
    hold: Option<Hold>,
    over: bool,
    /// How far the bar has swelled.
    swell: Spring,
    /// What is still to go of a press's way to the pointer, so the bar glides there.
    behind: Spring,
}

impl Default for Seek {
    fn default() -> Self {
        Self {
            hold: None,
            over: false,
            swell: Spring::new(0.0, SpringConfig::ISLAND),
            behind: Spring::new(0.0, SpringConfig::FOLD),
        }
    }
}

impl Seek {
    /// Take in a touch of the bar while the track is at `progress`: where to play from, when
    /// that asks for it.
    pub fn touch(&mut self, touch: Touch, progress: Option<Progress>) -> Option<Duration> {
        // The track changed under the pointer, or its length went: there is no place to give.
        let held = self.hold.filter(|hold| !hold.let_go);
        if held.is_some_and(|hold| progress.map(|p| p.length) != Some(hold.length)) {
            self.hold = None;
        }
        let mut place = None;
        match touch {
            Touch::Over(over) => self.over = over,
            Touch::Press(at) => {
                if let Some(progress) = progress {
                    let at = at.clamp(0.0, 1.0);
                    self.behind.value = (self.fraction(progress) - at) * FULL;
                    self.hold = Some(Hold {
                        at,
                        length: progress.length,
                        let_go: false,
                    });
                }
            }
            Touch::Drag(at) => {
                if let Some(hold) = self.hold.as_mut().filter(|hold| !hold.let_go) {
                    hold.at = at.clamp(0.0, 1.0);
                }
            }
            Touch::LetGo => {
                if let Some(hold) = self.hold.as_mut().filter(|hold| !hold.let_go) {
                    hold.let_go = true;
                    place = Some(hold.length.mul_f32(hold.at));
                }
            }
        }
        let swelled = self.over || self.is_held();
        self.swell.set_target(if swelled { FULL } else { 0.0 });
        place
    }

    /// The player heard from the app: a place let go is now in what it says, or lost.
    pub fn heard(&mut self) {
        self.hold = self.hold.filter(|hold| !hold.let_go);
    }

    /// The pointer has the bar.
    pub fn is_held(&self) -> bool {
        self.hold.is_some_and(|hold| !hold.let_go)
    }

    /// The times to show for `progress`: the pointer's place while it has one.
    pub fn shown(&self, progress: Progress) -> Progress {
        match self.hold.filter(|hold| hold.length == progress.length) {
            Some(hold) => Progress {
                elapsed: hold.length.mul_f32(hold.at),
                ..progress
            },
            None => progress,
        }
    }

    /// How full to draw the bar.
    pub fn fraction(&self, progress: Progress) -> f32 {
        (self.shown(progress).fraction() + self.behind.value / FULL).clamp(0.0, 1.0)
    }

    /// How far the bar has swelled, 0 at rest to 1, and a little past it on the way.
    pub fn swell(&self) -> f32 {
        self.swell.value / FULL
    }

    /// Advance the motion; true while any of it still runs. A bar that isn't `shown` can't hear the
    /// pointer leave it or let it go.
    pub fn step(&mut self, dt: f32, shown: bool) -> bool {
        if !shown && (self.over || self.is_held()) {
            self.over = false;
            self.hold = None;
            self.swell.set_target(0.0);
        }
        self.swell.step(dt) | self.behind.step(dt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 120.0;
    const S: fn(u64) -> Duration = Duration::from_secs;

    fn at(elapsed: u64) -> Progress {
        Progress {
            elapsed: S(elapsed),
            length: S(200),
        }
    }

    #[test]
    fn a_click_seeks_once_where_it_was_let_go() {
        let mut seek = Seek::default();
        assert_eq!(seek.touch(Touch::Press(0.5), Some(at(20))), None);
        assert!(seek.is_held());
        assert_eq!(seek.shown(at(20)).elapsed, S(100));
        assert_eq!(seek.touch(Touch::LetGo, Some(at(20))), Some(S(100)));
        assert_eq!(seek.touch(Touch::LetGo, Some(at(20))), None, "only once");
        // It doesn't fall back to the old place while the app is asked.
        assert_eq!(seek.shown(at(20)).elapsed, S(100));
        seek.heard();
        assert_eq!(seek.shown(at(101)).elapsed, S(101));
    }

    #[test]
    fn a_drag_follows_the_pointer_and_stops_at_the_ends() {
        let mut seek = Seek::default();
        seek.touch(Touch::Press(0.5), Some(at(20)));
        assert_eq!(seek.touch(Touch::Drag(0.25), Some(at(21))), None);
        assert_eq!(seek.shown(at(21)).elapsed, S(50));
        seek.heard();
        assert_eq!(
            seek.shown(at(21)).elapsed,
            S(50),
            "a report doesn't take it"
        );
        seek.touch(Touch::Drag(1.4), Some(at(22)));
        assert_eq!(seek.touch(Touch::LetGo, Some(at(22))), Some(S(200)));
    }

    #[test]
    fn a_new_track_under_the_pointer_is_not_sought_in() {
        let mut seek = Seek::default();
        seek.touch(Touch::Press(0.5), Some(at(20)));
        let next = Progress {
            elapsed: S(0),
            length: S(90),
        };
        assert_eq!(seek.shown(next).elapsed, S(0));
        assert_eq!(seek.touch(Touch::LetGo, Some(next)), None);
        assert!(!seek.is_held());
    }

    #[test]
    fn the_bar_glides_to_a_press_and_rests() {
        let mut seek = Seek::default();
        seek.touch(Touch::Press(0.5), Some(at(20)));
        assert!(
            (seek.fraction(at(20)) - 0.1).abs() < 1e-3,
            "from where it was"
        );
        let mut frames = 0;
        while seek.step(FRAME, true) {
            frames += 1;
            assert!(frames < 200, "it never rests");
        }
        assert!((seek.fraction(at(20)) - 0.5).abs() < 1e-3);
        assert_eq!(seek.swell(), 1.0);
        seek.touch(Touch::LetGo, Some(at(20)));
        assert!(seek.step(FRAME, true), "it shrinks back");
    }

    #[test]
    fn a_bar_that_goes_away_lets_go() {
        let mut seek = Seek::default();
        seek.touch(Touch::Over(true), Some(at(20)));
        seek.touch(Touch::Press(0.5), Some(at(20)));
        seek.step(FRAME, false);
        assert!(!seek.is_held());
        assert_eq!(seek.touch(Touch::LetGo, Some(at(20))), None);
        while seek.step(FRAME, false) {}
        assert_eq!(seek.swell(), 0.0);
    }
}
