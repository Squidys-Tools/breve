//! The glass every panel shares: how heavy it is (the *Glass* setting), how it looks (the *Glass
//! style* setting, [`style`]), and how often a live glass redraws.

pub mod optics;
pub mod style;

pub use self::optics::{Model, Optics};
pub use self::style::{Recipe, Style};

/// How much the glass hides what is behind it. Every pane, lens and fill reads it from here, so
/// they all match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Material {
    /// Light: what is behind stays recognisable.
    #[default]
    Clear,
    /// Heavier blur under a denser tint, so text over a busy background stays legible.
    Frosted,
}

impl Material {
    pub const ALL: [Material; 2] = [Material::Clear, Material::Frosted];

    /// The blur's standard deviation, in logical pixels.
    pub fn blur(self) -> f32 {
        match self {
            Material::Clear => 4.0,
            Material::Frosted => 12.0,
        }
    }

    /// A tint (0xRRGGBBAA) as this material draws it: frosted takes it part of the way to opaque.
    pub fn tint(self, rgba: u32) -> u32 {
        match self {
            Material::Clear => rgba,
            Material::Frosted => {
                let alpha = (rgba & 0xff) as f32;
                let denser = alpha + (255.0 - alpha) * FROST;
                (rgba & 0xffffff00) | denser.round() as u32
            }
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Material::Clear => "Clear",
            Material::Frosted => "Frosted",
        }
    }
}

/// How much of the way to opaque frosted glass takes a tint.
const FROST: f32 = 0.35;

/// Clean frames at full rate before a live glass slows down: about half a second at 30.
const SETTLE: u32 = 12;
/// While slowed, every this many clean frames is drawn anyway, in case a change went unreported.
const REFRESH: u32 = 5;

/// A live glass's pace: it follows what is behind at full rate while that changes, and slowly
/// once it has held still, redrawing only frames that changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pace {
    /// Frames in a row that reported no change.
    clean: u32,
}

/// What to do with a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// Copy it in and redraw.
    pub draw: bool,
    /// The rate changes: [`Pace::is_still`] says to which.
    pub repace: bool,
}

impl Pace {
    /// A frame arrived; `dirty` if anything in it changed, or if that can't be told.
    pub fn frame(&mut self, dirty: bool) -> Step {
        if dirty {
            let repace = self.is_still();
            self.clean = 0;
            return Step { draw: true, repace };
        }
        self.clean = self.clean.saturating_add(1);
        Step {
            draw: self.clean > SETTLE && (self.clean - SETTLE).is_multiple_of(REFRESH),
            repace: self.clean == SETTLE,
        }
    }

    /// Whether what is behind has held still long enough to follow it slowly.
    pub fn is_still(&self) -> bool {
        self.clean >= SETTLE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frosted_is_blurrier_and_denser_and_clear_changes_nothing() {
        assert!(Material::Frosted.blur() > Material::Clear.blur());
        assert_eq!(Material::Clear.tint(0x00000070), 0x00000070);
        let frosted = Material::Frosted.tint(0x12345670);
        assert_eq!(frosted & 0xffffff00, 0x12345600, "only the alpha changes");
        assert!(frosted & 0xff > 0x70);
        assert_eq!(Material::Frosted.tint(0x000000ff), 0x000000ff);
        assert_eq!(Material::Frosted.tint(0x00000000) & 0xff, 89);
    }

    #[test]
    fn changes_are_drawn_and_still_frames_are_not() {
        let mut pace = Pace::default();
        assert!(pace.frame(true).draw);
        let step = pace.frame(false);
        assert!(!step.draw && !step.repace);
    }

    #[test]
    fn slows_once_still_and_speeds_up_on_the_next_change() {
        let mut pace = Pace::default();
        let mut repaced = 0;
        for _ in 0..SETTLE {
            repaced += u32::from(pace.frame(false).repace);
        }
        assert_eq!(repaced, 1);
        assert!(pace.is_still());
        let step = pace.frame(true);
        assert_eq!(
            step,
            Step {
                draw: true,
                repace: true
            }
        );
        assert!(!pace.is_still());
        assert!(!pace.frame(true).repace, "already at full rate");
    }

    #[test]
    fn still_glass_still_refreshes_now_and_then() {
        let mut pace = Pace::default();
        let drawn = (0..SETTLE + 4 * REFRESH)
            .filter(|_| pace.frame(false).draw)
            .count();
        assert_eq!(drawn, 4);
    }
}
