//! How a panel of glass in the screen's corner comes and goes, and where it stands in its window.
//! It moves as the notch does, turned over: it grows up out of its bottom edge on the opening
//! spring, what it shows fading in as it lands, and leaves at its full size, sliding back down
//! through that edge. The window stays still all the while, so neither edge trails the other.

use crate::notch::page_shown;
use crate::slide::{self, Slide};
use crate::spring::{Spring, SpringConfig};

/// Clear window beside the panel and over it, for the spring to overshoot into.
pub const SIDE: f32 = 10.0;
pub const ROOM: f32 = 48.0;
/// How wide it is as it starts, as a share of its width: about what the peek is to the open notch.
const NARROW: f32 = 0.6;
/// A panel taller than any page of the notch springs as the launcher does: the notch's own bounce, a
/// share of the height, would throw it too far.
const TALL: f32 = 400.0;
/// A share of the whole as the spring counts it, whose idea of rest is a part of a pixel.
const WHOLE: f32 = 1000.0;

/// The edge that stays where it is as what the panel shows gets taller or shorter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Holds {
    Top,
    Bottom,
}

/// The panel in its window, logical pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Body {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Rise {
    width: f32,
    holds: Holds,
    /// As tall as what it shows.
    height: Spring,
    /// How far it has come up, of [`WHOLE`].
    up: Spring,
    /// The height its window has room for.
    base: f32,
    /// What it shows has been measured.
    measured: bool,
    leaving: Option<Slide>,
}

fn starting(height: f32) -> Spring {
    let config = match height > TALL {
        true => SpringConfig::ISLAND,
        false => SpringConfig::OPEN,
    };
    let mut up = Spring::new(0.0, config);
    up.set_target(WHOLE);
    up
}

impl Rise {
    /// A panel `width` wide, in a window with room for one `tallest` tall.
    pub fn new(width: f32, tallest: f32, holds: Holds) -> Self {
        Self {
            width,
            holds,
            height: Spring::new(0.0, SpringConfig::FOLD),
            up: starting(tallest),
            base: tallest,
            measured: false,
            leaving: None,
        }
    }

    /// What it shows is `wanted` tall now. The first time it comes up at that height. False if it
    /// already knew.
    pub fn fit(&mut self, wanted: f32) -> bool {
        if self.measured && (wanted - self.height.target).abs() < 0.5 {
            return false;
        }
        match self.measured {
            true => self.height.set_target(wanted),
            false => {
                self.height = Spring::new(wanted, SpringConfig::FOLD);
                self.up = starting(wanted);
            }
        }
        self.measured = true;
        self.make_room();
        true
    }

    pub fn is_measured(&self) -> bool {
        self.measured
    }

    /// The window takes the taller of two heights for the whole way between them.
    fn make_room(&mut self) {
        let needed = self.height.value.max(self.height.target);
        let settled = self.height.is_settled();
        if needed > self.base || (self.holds == Holds::Top && settled) {
            self.base = needed;
        }
    }

    pub fn leave(&mut self) {
        if self.leaving.is_none() {
            let far = self.height.value * self.share();
            self.leaving = Some(Slide::leaving(far, slide::duration(far)));
            self.up = Spring::new(self.up.value, SpringConfig::FOLD);
        }
    }

    pub fn is_leaving(&self) -> bool {
        self.leaving.is_some()
    }

    /// It has left, and its window can go.
    pub fn is_gone(&self) -> bool {
        (self.leaving).is_some_and(|slide| slide.is_gone(self.height.value * self.share()))
    }

    /// Come up again from nothing.
    pub fn restart(&mut self) {
        self.up = starting(self.height.value);
    }

    /// Advance by `dt` seconds. Returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if !self.measured {
            return false;
        }
        let growing = self.height.step(dt);
        self.make_room();
        match &mut self.leaving {
            Some(slide) => slide.step(dt),
            None => self.up.step(dt) | growing,
        }
    }

    fn share(&self) -> f32 {
        (self.up.value / WHOLE).max(0.0)
    }

    /// Its window's size.
    pub fn window(&self) -> (f32, f32) {
        (self.width + 2.0 * SIDE, ROOM + self.base)
    }

    /// The height it has, or had as it left: what its glass is shaded by.
    pub fn reach(&self) -> f32 {
        self.height.value
    }

    pub fn body(&self) -> Body {
        if !self.measured {
            return Body::default();
        }
        let share = self.share();
        let width = self.width * (NARROW + (1.0 - NARROW) * share);
        let lift = self.leaving.map_or(0.0, |slide| slide.lift());
        let height = (self.height.value * share - lift).max(0.0);
        let bottom = ROOM
            + match self.holds {
                Holds::Top => self.height.value,
                Holds::Bottom => self.base,
            };
        Body {
            left: SIDE + (self.width - width) / 2.0,
            top: bottom - height,
            width,
            height,
        }
    }

    /// How much of what it shows can be seen, 0 to 1. Leaving, it stays as it was.
    pub fn shown(&self) -> f32 {
        page_shown(self.share(), 1.0, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 120.0;

    fn up(tallest: f32, holds: Holds, height: f32) -> Rise {
        let mut rise = Rise::new(300.0, tallest, holds);
        rise.fit(height);
        while rise.step(FRAME) {}
        rise
    }

    fn bottom(body: Body) -> f32 {
        body.top + body.height
    }

    #[test]
    fn nothing_shows_until_it_is_measured() {
        let mut rise = Rise::new(300.0, 400.0, Holds::Bottom);
        assert!(!rise.step(FRAME));
        assert_eq!(rise.body(), Body::default());
    }

    #[test]
    fn it_grows_up_from_its_bottom_edge_and_stays_in_its_window() {
        for (holds, tallest, height) in [(Holds::Top, 0.0, 660.0), (Holds::Bottom, 420.0, 120.0)] {
            let mut rise = Rise::new(300.0, tallest, holds);
            rise.fit(height);
            let edge = bottom(rise.body());
            let mut tallest_seen: f32 = 0.0;
            while rise.step(FRAME) {
                let body = rise.body();
                assert!((bottom(body) - edge).abs() < 0.01, "its bottom moved");
                assert!(body.left >= 0.0 && body.top >= 0.0, "cut off: {body:?}");
                tallest_seen = tallest_seen.max(body.height);
            }
            assert!(tallest_seen > height * 1.03, "no bounce");
            let (width, tall) = rise.window();
            let rest = Body {
                left: SIDE,
                top: tall - height,
                width: width - 2.0 * SIDE,
                height,
            };
            assert_eq!(rise.body(), rest);
            assert_eq!(rise.shown(), 1.0);
        }
    }

    #[test]
    fn it_keeps_the_edge_it_holds_as_it_gets_taller_and_shorter() {
        for wanted in [500.0, 200.0] {
            let mut rise = up(0.0, Holds::Top, 400.0);
            let top = rise.body().top;
            rise.fit(wanted);
            assert_eq!(rise.window().1, ROOM + wanted.max(400.0), "room at once");
            while rise.step(FRAME) {
                assert!((rise.body().top - top).abs() < 0.01);
            }
            assert_eq!(rise.window().1, ROOM + wanted, "and no more once there");

            let mut rise = up(600.0, Holds::Bottom, 400.0);
            let edge = bottom(rise.body());
            rise.fit(wanted);
            while rise.step(FRAME) {
                assert!((bottom(rise.body()) - edge).abs() < 0.01);
            }
            assert_eq!(rise.window().1, ROOM + 600.0, "its window never changes");
        }
    }

    #[test]
    fn it_leaves_through_its_bottom_edge_in_the_notchs_time() {
        let mut rise = up(0.0, Holds::Top, 600.0);
        let edge = bottom(rise.body());
        rise.leave();
        let mut time = 0.0;
        while !rise.is_gone() {
            rise.step(FRAME);
            time += FRAME;
            assert!((bottom(rise.body()) - edge).abs() < 0.01);
            assert_eq!(rise.shown(), 1.0, "what it shows goes with it");
            assert!(time < 1.0, "never left");
        }
        assert!((time - slide::PAGE).abs() < 0.02, "took {time}s");
    }

    #[test]
    fn one_closed_as_it_comes_up_leaves_from_where_it_is() {
        let mut rise = Rise::new(300.0, 0.0, Holds::Top);
        rise.fit(600.0);
        for _ in 0..6 {
            rise.step(FRAME);
        }
        let height = rise.body().height;
        rise.leave();
        while !rise.is_gone() {
            rise.step(FRAME);
            assert!(rise.body().height <= height, "it still grew");
        }
    }
}
