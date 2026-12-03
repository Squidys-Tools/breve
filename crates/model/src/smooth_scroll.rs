//! A list scrolled by the wheel that glides to where the wheel sends it instead of jumping: the
//! offset springs to a target the wheel moves, kept between the top and the end of the content.

use crate::spring::{Spring, SpringConfig};

/// Critically damped, so a glide never runs past the end and bounces back.
const GLIDE: SpringConfig = SpringConfig {
    stiffness: 320.0,
    damping: 36.0,
    mass: 1.0,
};

#[derive(Clone, Copy, Debug)]
pub struct SmoothScroll {
    spring: Spring,
    /// How far the content can scroll: its height less the viewport's, never below 0.
    max: f32,
}

impl Default for SmoothScroll {
    fn default() -> Self {
        Self {
            spring: Spring::new(0.0, GLIDE),
            max: 0.0,
        }
    }
}

impl SmoothScroll {
    /// The content is `content` tall in a viewport `viewport` tall. A shrunken list pulls the
    /// offset back inside it.
    pub fn fit(&mut self, content: f32, viewport: f32) {
        self.max = (content - viewport).max(0.0);
        self.spring.target = self.spring.target.clamp(0.0, self.max);
        self.spring.value = self.spring.value.min(self.max);
    }

    /// A wheel turn of `delta` pixels, positive towards the top, as the platform reports it.
    pub fn wheel(&mut self, delta: f32) {
        self.spring
            .set_target((self.spring.target - delta).clamp(0.0, self.max));
    }

    /// Back to the top at once, for new content.
    pub fn reset(&mut self) {
        self.spring = Spring::new(0.0, GLIDE);
    }

    /// How far the content is scrolled, 0 at the top.
    pub fn offset(&self) -> f32 {
        self.spring.value
    }

    /// Advance by `dt` seconds; true while it still glides.
    pub fn step(&mut self, dt: f32) -> bool {
        self.spring.step(dt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(scroll: &mut SmoothScroll) {
        while scroll.step(1.0 / 60.0) {}
    }

    #[test]
    fn the_wheel_glides_between_the_top_and_the_end() {
        let mut scroll = SmoothScroll::default();
        scroll.fit(500.0, 200.0);
        scroll.wheel(-120.0);
        assert!(scroll.step(1.0 / 60.0), "it glides rather than jumps");
        assert!(scroll.offset() > 0.0 && scroll.offset() < 120.0);
        settle(&mut scroll);
        assert_eq!(scroll.offset(), 120.0);
        for _ in 0..10 {
            scroll.wheel(-120.0);
        }
        settle(&mut scroll);
        assert_eq!(scroll.offset(), 300.0, "no further than the end");
        scroll.wheel(1000.0);
        settle(&mut scroll);
        assert_eq!(scroll.offset(), 0.0, "no further than the top");
    }

    #[test]
    fn the_glide_never_overshoots_the_end() {
        let mut scroll = SmoothScroll::default();
        scroll.fit(300.0, 200.0);
        scroll.wheel(-100.0);
        while scroll.step(1.0 / 120.0) {
            assert!(scroll.offset() <= 100.0 + 0.05);
        }
    }

    #[test]
    fn content_that_fits_or_shrinks_pulls_the_offset_in() {
        let mut scroll = SmoothScroll::default();
        scroll.fit(150.0, 200.0);
        scroll.wheel(-120.0);
        settle(&mut scroll);
        assert_eq!(scroll.offset(), 0.0, "nothing to scroll");
        scroll.fit(600.0, 200.0);
        scroll.wheel(-360.0);
        settle(&mut scroll);
        scroll.fit(300.0, 200.0);
        assert_eq!(scroll.offset(), 100.0);
        settle(&mut scroll);
        assert_eq!(scroll.offset(), 100.0);
    }
}
