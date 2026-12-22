//! How the notch leaves: it keeps its size and what it shows, and slides straight up through the
//! top edge, speeding up as it goes. Caught on its way, it comes back down on the opening spring.

use crate::spring::{Spring, SpringConfig};

/// How long an open notch takes to leave, and a small drop (the peek, a HUD, a glance's row).
pub const PAGE: f32 = 0.200;
pub const SMALL: f32 = 0.140;
/// A notch no taller than this is a small drop.
const SMALL_HEIGHT: f32 = 70.0;

/// The slide aims this many times as far as it has to go, so it crosses the edge at speed
/// rather than creeping up to it.
const PAST: f32 = 2.0;
/// Where `(1 + t)e^-t` is a half: a critically damped spring of frequency `w` is half way to its
/// target, which is where the notch has left, after `HALF_WAY / w` seconds.
const HALF_WAY: f32 = 1.678_35;

/// How long a notch `height` tall takes to leave.
pub fn duration(height: f32) -> f32 {
    if height <= SMALL_HEIGHT { SMALL } else { PAGE }
}

/// A notch on its way out, or on its way back from there.
#[derive(Clone, Copy, Debug)]
pub struct Slide {
    /// How far up the notch has moved, logical pixels.
    lift: Spring,
    returning: bool,
}

impl Slide {
    /// Leave through the edge, `far` pixels away, in `seconds`.
    pub fn leaving(far: f32, seconds: f32) -> Self {
        let mut slide = Self {
            lift: Spring::new(0.0, leave(seconds)),
            returning: false,
        };
        slide.lift.set_target(far * PAST);
        slide
    }

    /// Leave after all, from wherever the way back had got to.
    pub fn leave_again(&mut self, far: f32, seconds: f32) {
        self.returning = false;
        self.lift.set_config(leave(seconds));
        self.lift.set_target(far * PAST);
    }

    /// Opened again before it was gone: come back down.
    pub fn come_back(&mut self) {
        self.returning = true;
        self.lift.set_config(SpringConfig::OPEN);
        self.lift.set_target(0.0);
    }

    pub fn is_returning(&self) -> bool {
        self.returning
    }

    /// Advance by `dt` seconds. Returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        self.lift.step(dt)
    }

    /// How far above its place the notch is drawn.
    pub fn lift(&self) -> f32 {
        self.lift.value.max(0.0)
    }

    /// How much taller the notch is drawn as the way back overshoots: moved lower, it would leave
    /// a gap under the screen's edge.
    pub fn stretch(&self) -> f32 {
        (-self.lift.value).max(0.0)
    }

    /// Whether a notch reaching `depth` pixels down has left the screen.
    pub fn is_gone(&self, depth: f32) -> bool {
        !self.returning && depth - self.lift() < 1.0
    }
}

/// Critically damped, so it starts soft and never turns back.
fn leave(seconds: f32) -> SpringConfig {
    let frequency = HALF_WAY / seconds;
    SpringConfig {
        stiffness: frequency * frequency,
        damping: 2.0 * frequency,
        mass: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 240.0;

    fn time_to_leave(far: f32, seconds: f32) -> f32 {
        let mut slide = Slide::leaving(far, seconds);
        let mut time = 0.0;
        while !slide.is_gone(far) {
            slide.step(FRAME);
            time += FRAME;
            assert!(time < 2.0, "never left");
        }
        time
    }

    #[test]
    fn a_page_leaves_in_its_time_however_tall_and_a_small_drop_sooner() {
        for far in [142.0, 152.0, 236.0, 320.0] {
            let time = time_to_leave(far, duration(far));
            assert!((time - PAGE).abs() < 0.015, "{far} px took {time}s");
        }
        let time = time_to_leave(32.0, duration(32.0));
        assert!((time - SMALL).abs() < 0.015, "a small drop took {time}s");
    }

    #[test]
    fn it_starts_soft_and_crosses_the_edge_at_speed() {
        let mut slide = Slide::leaving(152.0, PAGE);
        slide.step(1.0 / 60.0);
        assert!(slide.lift() < 5.0, "jumped {}", slide.lift());
        let mut last = slide.lift();
        let mut step = 0.0;
        while !slide.is_gone(152.0) {
            slide.step(FRAME);
            assert!(slide.lift() >= last, "turned back");
            step = slide.lift() - last;
            last = slide.lift();
        }
        assert!(step > 3.0, "creeping at the edge: {step} px a frame");
    }

    #[test]
    fn caught_on_its_way_it_comes_back_and_stretches_rather_than_gaping() {
        let mut slide = Slide::leaving(142.0, PAGE);
        for _ in 0..20 {
            slide.step(FRAME);
        }
        assert!(slide.lift() > 20.0);
        slide.come_back();
        let mut stretch: f32 = 0.0;
        while slide.step(FRAME) {
            assert!(!slide.is_gone(142.0));
            assert!(slide.lift() >= 0.0);
            stretch = stretch.max(slide.stretch());
        }
        assert!((0.5..30.0).contains(&stretch), "stretched {stretch}");
        assert_eq!((slide.lift(), slide.stretch()), (0.0, 0.0));
    }

    #[test]
    fn closed_again_on_its_way_back_it_leaves() {
        let mut slide = Slide::leaving(142.0, PAGE);
        for _ in 0..20 {
            slide.step(FRAME);
        }
        slide.come_back();
        slide.step(FRAME);
        slide.leave_again(142.0, PAGE);
        let mut frames = 0;
        while !slide.is_gone(142.0) {
            slide.step(FRAME);
            frames += 1;
            assert!(frames < 100, "never left");
        }
    }
}
