//! The glass every panel shares: how heavy it is (the *Glass* setting).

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

    /// The page capsule's: clear enough to make out what its rim bends.
    pub fn capsule_blur(self) -> f32 {
        match self {
            Material::Clear => 0.7,
            Material::Frosted => 6.0,
        }
    }

    /// A lens's: a clear `panel`'s is lighter than the notch's, but not so light that what is behind
    /// is read along with its titles.
    pub fn lens_blur(self, panel: bool) -> f32 {
        match self {
            Material::Clear if panel => 2.0,
            Material::Clear | Material::Frosted => self.blur(),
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
}
