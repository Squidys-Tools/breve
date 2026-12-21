//! How the panel comes and goes, as the notch does: it grows out of a bar half its width on the
//! notch's opening spring, overshooting a little, while the cards fade in over the second half of
//! the growth and drop into place; it folds back on the notch's folding spring, without a
//! bounce, the cards gone in the first quarter.

use crate::notch::{SETTLE, page_shown};
use crate::spring::{Spring, SpringConfig, stretched};

/// The panel's width before it opens and once it has folded, as a share of its own.
const FROM: f32 = 0.5;
/// Where a fold aims below no height, as a share of the panel's: the fold's last stretch
/// comes at speed rather than creeping, which would leave a hairline in the middle of the screen.
const PAST: f32 = 0.15;

/// The panel's two springing sides, logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    width: Spring,
    height: Spring,
    /// The panel's own size, which it grows to.
    size: (f32, f32),
    open: bool,
    /// It has landed since it opened: a resize then doesn't fade the cards.
    arrived: bool,
}

impl Motion {
    /// A panel of `size` about to open.
    pub fn opening(size: (f32, f32)) -> Self {
        let mut motion = Self {
            width: Spring::new(size.0 * FROM, SpringConfig::OPEN),
            height: Spring::new(0.0, SpringConfig::OPEN),
            size,
            open: true,
            arrived: false,
        };
        motion.aim();
        motion
    }

    /// The panel is now `size`, as when a window in it closes: spring to it.
    pub fn resize(&mut self, size: (f32, f32)) {
        self.size = size;
        self.aim();
    }

    /// Fold away.
    pub fn fold(&mut self) {
        self.open = false;
        for side in [&mut self.width, &mut self.height] {
            side.set_config(SpringConfig::FOLD);
        }
        self.aim();
    }

    fn aim(&mut self) {
        let (width, height) = if self.open {
            self.size
        } else {
            (self.size.0 * FROM, -self.size.1 * PAST)
        };
        self.width.set_target(width);
        self.height.set_target(height);
    }

    /// Advance by `dt` seconds. Returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        let width = self.width.step(dt);
        let moving = self.height.step(dt) | width;
        self.arrived |= self.landed();
        if !self.open && self.height.value <= 0.0 {
            self.width = Spring::new(self.width.target, SpringConfig::FOLD);
            self.height = Spring::new(0.0, SpringConfig::FOLD);
            return false;
        }
        moving
    }

    /// The size to draw the panel this frame.
    pub fn drawn(&self) -> (f32, f32) {
        stretched(&self.width, &self.height)
    }

    /// How much of the cards shows, 0 to 1, for a panel drawn `height` tall.
    pub fn shown(&self, height: f32) -> f32 {
        if self.open && self.arrived {
            1.0
        } else {
            page_shown(height, self.size.1, self.open)
        }
    }

    /// How far above their place the cards are, for a panel drawn `height` tall.
    pub fn drop(&self, height: f32) -> f32 {
        SETTLE * (1.0 - self.shown(height))
    }

    /// Open and at rest: the pointer may choose a card.
    pub fn landed(&self) -> bool {
        self.open && self.width.is_settled() && self.height.is_settled()
    }

    /// Folded away and at rest: the window can go.
    pub fn folded(&self) -> bool {
        !self.open && self.height.value <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 120.0;
    const SIZE: (f32, f32) = (980.0, 640.0);

    #[test]
    fn opens_with_a_little_overshoot_and_the_cards_arrive_late() {
        let mut motion = Motion::opening(SIZE);
        assert_eq!(motion.drawn(), (SIZE.0 * FROM, 0.0));
        assert_eq!(motion.shown(motion.drawn().1), 0.0);
        let mut tallest: f32 = 0.0;
        let mut time = 0.0;
        while motion.step(FRAME) {
            time += FRAME;
            assert!(time < 2.0, "never landed");
            let height = motion.drawn().1;
            tallest = tallest.max(height);
            if height < SIZE.1 * 0.4 {
                assert_eq!(motion.shown(height), 0.0, "the shape leads");
            }
        }
        assert!(tallest > SIZE.1 * 1.05, "no bounce: {tallest}");
        assert!(tallest < SIZE.1 * 1.2, "too much bounce: {tallest}");
        assert!(motion.landed());
        assert_eq!(motion.drawn(), SIZE);
        assert_eq!(motion.shown(SIZE.1), 1.0);
        assert_eq!(motion.drop(SIZE.1), 0.0);
    }

    #[test]
    fn folds_fast_without_a_bounce_and_the_cards_go_first() {
        let mut motion = Motion::opening(SIZE);
        while motion.step(FRAME) {}
        motion.fold();
        assert!(!motion.landed());
        let mut time = 0.0;
        while motion.step(FRAME) {
            time += FRAME;
            let (width, height) = motion.drawn();
            assert!(height >= 0.0 && width >= 0.0, "passed the fold");
            if height > SIZE.1 * 0.7 && height < SIZE.1 * 0.95 {
                assert!(motion.shown(height) < 1.0, "the cards linger");
            }
            if height < SIZE.1 * 0.7 {
                assert_eq!(motion.shown(height), 0.0, "the cards linger");
            }
            if time > 0.25 {
                assert!(height < SIZE.1 * 0.05, "slow fold: {height} at {time}s");
            }
        }
        assert!(motion.folded());
        assert!(time < 0.25, "a hairline lingers: {time}s");
    }

    #[test]
    fn a_new_size_springs_without_hiding_the_cards() {
        let mut motion = Motion::opening(SIZE);
        while motion.step(FRAME) {}
        let smaller = (SIZE.0, SIZE.1 - 200.0);
        motion.resize(smaller);
        while motion.step(FRAME) {
            assert_eq!(motion.shown(motion.drawn().1), 1.0);
        }
        assert_eq!(motion.drawn(), smaller);
    }
}
