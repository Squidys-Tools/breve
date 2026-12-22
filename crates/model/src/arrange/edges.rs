//! A box on springs, a spring to a side: the preview on its way to the place picked.

use crate::spring::{Spring, SpringConfig};

/// Quick to set off, and barely past the place before it rests.
const GLIDE: SpringConfig = SpringConfig {
    stiffness: 480.0,
    damping: 38.0,
    mass: 1.0,
};

/// Left, top, right and bottom.
#[derive(Clone, Debug)]
pub struct Edges([Spring; 4]);

impl Edges {
    /// At rest at `sides`.
    pub fn new(sides: [f32; 4]) -> Self {
        Self(sides.map(|side| Spring::new(side, GLIDE)))
    }

    pub fn glide_to(&mut self, sides: [f32; 4]) {
        for (spring, side) in self.0.iter_mut().zip(sides) {
            spring.set_target(side);
        }
    }

    /// Advance by `dt` seconds. True while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        (self.0.iter_mut()).fold(false, |moving, spring| spring.step(dt) | moving)
    }

    pub fn sides(&self) -> [f32; 4] {
        [0, 1, 2, 3].map(|side| self.0[side].value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_side_arrives_and_none_is_left_behind() {
        let mut edges = Edges::new([0.0; 4]);
        let there = [10.0, 200.0, 960.0, 1040.0];
        edges.glide_to(there);
        let mut frames = 0;
        while edges.step(1.0 / 60.0) {
            frames += 1;
            assert!(frames < 90, "still moving after a second and a half");
        }
        assert_eq!(edges.sides(), there);
    }
}
