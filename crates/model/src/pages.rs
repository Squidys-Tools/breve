//! A strip that turns a whole page at a time, as the kits' and the ledge's do: which page shows, and
//! what a swipe or the wheel does to it.

use std::time::Instant;

use crate::pager::{Step, Swipe};

/// What a scroll over the strip did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scrolled {
    /// It turned the strip a page.
    Turned,
    /// The strip kept it: it is on its way to a turn, or the rest of a swipe that made one.
    Kept,
    /// There is no page its way: the island's own pages take it.
    Passed,
}

/// Which page of the strip shows. A swipe or the wheel turns it a page at a time, never part way,
/// and a swipe that turned it is kept until it ends, so one swipe can't turn the strip and then
/// the island's page too.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pages {
    at: usize,
    swipe: Swipe,
}

impl Pages {
    /// The page that shows, from 0.
    pub fn at(&self) -> usize {
        self.at
    }

    /// Show page `at`, or the last of `count` if there are fewer.
    pub fn show(&mut self, at: usize, count: usize) {
        self.at = at.min(count.saturating_sub(1));
    }

    /// A scroll of `dx`, `dy` (logical pixels, GPUI's sign) over a strip of `count` pages. Either
    /// way turns it, as the wheel scrolls a sideways strip: down and right move on. `notch`: it is
    /// a mouse wheel's notch, which turns a page by itself; a touchpad's swipe travels first.
    pub fn scroll(
        &mut self,
        dx: f32,
        dy: f32,
        notch: bool,
        count: usize,
        now: Instant,
    ) -> Scrolled {
        let delta = if dx.abs() >= dy.abs() { dx } else { dy };
        if self.swipe.turned(now) {
            self.swipe.scroll(delta, 0.0, now);
            return Scrolled::Kept;
        }
        let room = match delta {
            delta if delta < 0.0 => self.at + 1 < count,
            delta if delta > 0.0 => self.at > 0,
            _ => false,
        };
        if !room {
            return Scrolled::Passed;
        }
        let turn = match notch {
            true => self.swipe.notch(delta, now),
            false => self.swipe.scroll(delta, 0.0, now),
        };
        match turn {
            Some(Step::On) => self.at += 1,
            Some(Step::Back) => self.at -= 1,
            None => return Scrolled::Kept,
        }
        Scrolled::Turned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swipe_turns_one_page_and_keeps_the_rest_of_itself() {
        let start = Instant::now();
        let at = |ms| start + std::time::Duration::from_millis(ms);
        let mut pages = Pages::default();
        assert_eq!(pages.scroll(-20.0, 0.0, false, 3, at(0)), Scrolled::Kept);
        assert_eq!(pages.scroll(-20.0, 0.0, false, 3, at(16)), Scrolled::Turned);
        assert_eq!(pages.at(), 1);
        assert_eq!(
            pages.scroll(-200.0, 0.0, false, 3, at(32)),
            Scrolled::Kept,
            "the same swipe neither turns again nor reaches the island"
        );
        assert_eq!(
            pages.scroll(-60.0, 0.0, false, 3, at(500)),
            Scrolled::Turned
        );
        assert_eq!(pages.at(), 2);
        assert_eq!(
            pages.scroll(-60.0, 0.0, false, 3, at(1000)),
            Scrolled::Passed,
            "past the last page, the island turns"
        );
        assert_eq!(
            pages.scroll(60.0, 0.0, false, 3, at(1500)),
            Scrolled::Turned
        );
        assert_eq!(pages.at(), 1);
    }

    #[test]
    fn the_wheel_turns_a_page_a_notch() {
        let start = Instant::now();
        let at = |ms| start + std::time::Duration::from_millis(ms);
        let mut pages = Pages::default();
        assert_eq!(
            pages.scroll(0.0, -16.0, true, 2, at(0)),
            Scrolled::Turned,
            "down moves on"
        );
        assert_eq!(pages.scroll(0.0, -16.0, true, 2, at(400)), Scrolled::Passed);
        assert_eq!(pages.scroll(0.0, 16.0, true, 2, at(800)), Scrolled::Turned);
        assert_eq!(pages.at(), 0);
        assert_eq!(pages.scroll(0.0, 16.0, true, 1, at(1200)), Scrolled::Passed);
    }

    #[test]
    fn a_shorter_strip_shows_its_last_page() {
        let mut pages = Pages::default();
        pages.show(3, 2);
        assert_eq!(pages.at(), 1);
        pages.show(3, 0);
        assert_eq!(pages.at(), 0);
    }
}
