//! A switch being flipped: its knob springs across, and swells into a drop of clear glass from the
//! press until it lands, as macOS's does.

use crate::spring::{Spring, SpringConfig};

/// The springs run 0 to 100: their rest thresholds suit pixels, not shares.
const FULL: f32 = 100.0;

#[derive(Clone, Copy, Debug)]
pub struct Flip {
    /// The knob's place, off to on.
    knob: Spring,
    /// How far it has swelled into glass.
    swell: Spring,
    held: bool,
}

impl Flip {
    /// The switch is pressed, `on` or not. It stays as it is until [`Self::turn`].
    pub fn press(on: bool) -> Self {
        let mut flip = Self {
            knob: Spring::new(place(on), SpringConfig::ISLAND),
            swell: Spring::new(0.0, SpringConfig::ISLAND),
            held: true,
        };
        flip.swell.set_target(FULL);
        flip
    }

    /// Pressed again, perhaps before it landed.
    pub fn press_again(&mut self) {
        self.held = true;
        self.swell.set_target(FULL);
    }

    /// The press ended off the switch: the knob shrinks back where it was.
    pub fn release(&mut self) {
        self.held = false;
        self.land();
    }

    /// The press flips it.
    pub fn turn(&mut self, on: bool) {
        self.held = false;
        self.knob.set_target(place(on));
        self.land();
    }

    pub fn is_on(&self) -> bool {
        self.knob.target == FULL
    }

    /// Where the knob is, 0 off to 1 on and a little past either as it lands.
    pub fn at(&self) -> f32 {
        self.knob.value / FULL
    }

    /// 0 for a solid knob at its own size, 1 for a swelled glass one.
    pub fn swell(&self) -> f32 {
        (self.swell.value / FULL).clamp(0.0, 1.0)
    }

    /// Advance by `dt` seconds. Returns true while still moving: never for a press held still.
    pub fn step(&mut self, dt: f32) -> bool {
        let moving = self.knob.step(dt);
        self.land();
        self.swell.step(dt) | moving
    }

    /// Solid again once the knob is nearly there.
    fn land(&mut self) {
        let near = (self.knob.target - self.knob.value).abs() < FULL * 0.15;
        if !self.held && near {
            self.swell.set_target(0.0);
        }
    }
}

fn place(on: bool) -> f32 {
    if on { FULL } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;

    fn settle(flip: &mut Flip) {
        for _ in 0..600 {
            if !flip.step(FRAME) {
                return;
            }
        }
        panic!("still moving after ten seconds: {flip:?}");
    }

    #[test]
    fn a_held_press_swells_and_rests_without_flipping() {
        let mut flip = Flip::press(false);
        settle(&mut flip);
        assert_eq!((flip.at(), flip.swell(), flip.is_on()), (0.0, 1.0, false));
        flip.release();
        settle(&mut flip);
        assert_eq!((flip.at(), flip.swell(), flip.is_on()), (0.0, 0.0, false));
    }

    #[test]
    fn it_is_glass_on_the_way_across_and_solid_once_there() {
        // A click so quick that no frame came between the press and its end.
        let mut flip = Flip::press(false);
        flip.turn(true);
        assert!(flip.is_on());
        let mut most: f32 = 0.0;
        while flip.at() < 0.5 {
            assert!(flip.step(FRAME));
            most = most.max(flip.swell());
        }
        assert!(most > 0.4, "swelled only to {most}");
        settle(&mut flip);
        assert_eq!((flip.at(), flip.swell()), (1.0, 0.0));
    }

    #[test]
    fn flipped_back_midway_it_turns_round_from_where_it_is() {
        let mut flip = Flip::press(false);
        flip.turn(true);
        for _ in 0..5 {
            flip.step(FRAME);
        }
        let midway = flip.at();
        flip.press_again();
        flip.turn(false);
        assert_eq!(flip.at(), midway);
        settle(&mut flip);
        assert_eq!((flip.at(), flip.is_on()), (0.0, false));
    }
}
