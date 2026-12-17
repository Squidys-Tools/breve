//! The glass's look, the *Glass style* setting: how much a lens bends, lights and tints what is
//! behind it, and how the fills, rims, page capsule and media buttons sit on it. Every glass reads
//! its recipe from here, as it reads its weight from [`super::Material`].

/// A look for every glass. Breve's own is the default; Deep, Pearl and Halo follow three
/// notch apps' liquid glass, and Lumen is breve's take on where they lead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// A soft round bevel, a light blur and a lit rim: the look breve shipped with.
    #[default]
    Breve,
    /// Clear dark glass: black only where the peek sits, then a long fade into a deep, sharp bend
    /// across the whole lower body. No rim, and plain glyphs on the glass.
    Deep,
    /// Milky glass: a grey tint and a white haze over a deep, lightly blurred bend, so what is
    /// behind turns pale, with an opaque dark page capsule and glass pills under the buttons that
    /// are on.
    Pearl,
    /// Clear glass lit from its rim: a bright edge and glow, a warm dark top fading out early, a
    /// glass page capsule that bends too, and rounded-square glass pills under the buttons.
    Halo,
    /// Frosted cobalt: a blue tint through the whole body, no black band beyond the peek, a heavy
    /// blur and a cool lit rim, with round glass pills.
    Lumen,
}

impl Style {
    pub const ALL: [Style; 5] = [
        Style::Breve,
        Style::Deep,
        Style::Pearl,
        Style::Halo,
        Style::Lumen,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Style::Breve => "Breve",
            Style::Deep => "Deep",
            Style::Pearl => "Pearl",
            Style::Halo => "Halo",
            Style::Lumen => "Lumen",
        }
    }

    /// Its name where it is saved and in `BREVE_GLASS_STYLE`: never rename one.
    pub fn id(self) -> &'static str {
        match self {
            Style::Breve => "breve",
            Style::Deep => "deep",
            Style::Pearl => "pearl",
            Style::Halo => "halo",
            Style::Lumen => "lumen",
        }
    }

    pub fn from_id(id: &str) -> Option<Style> {
        Style::ALL.into_iter().find(|style| style.id() == id)
    }

    pub fn recipe(self) -> Recipe {
        match self {
            Style::Breve => Recipe {
                optics: Optics {
                    bevel: 36.0,
                    strength: 34.0,
                    profile: 2.0,
                    dispersion: 0.08,
                    blur: 1.0,
                    saturation: 1.35,
                    haze: 0.0,
                    rim_light: 1.0,
                    rim_shade: 0.15,
                    glow: 0.0,
                    soften: 0.0,
                },
                black_until: 0.45,
                clear_from: 1.0,
                lens_floor: 0x00000040,
                floating_lens_floor: 0x00000090,
                tint: 0x000000,
                rim: Some(0xffffff38),
                edge: 0xffffff24,
                capsule: Capsule {
                    fill: 0x000000b3,
                    edge: 0xffffff24,
                    active: 0xffffff2e,
                    lens: false,
                },
                button: Button {
                    radius: 10.0,
                    hover: 0xffffff14,
                    on: None,
                },
            },
            Style::Deep => Recipe {
                optics: Optics {
                    bevel: 80.0,
                    strength: 85.0,
                    profile: 1.4,
                    dispersion: 0.03,
                    blur: 0.15,
                    saturation: 1.45,
                    haze: 0.0,
                    rim_light: 0.25,
                    rim_shade: 0.25,
                    glow: 0.0,
                    soften: 0.8,
                },
                black_until: 0.20,
                clear_from: 0.42,
                lens_floor: 0x00000000,
                floating_lens_floor: 0x00000060,
                tint: 0x000000,
                rim: None,
                edge: 0xffffff14,
                capsule: Capsule {
                    fill: 0x000000d9,
                    edge: 0xffffff14,
                    active: 0xffffff24,
                    lens: false,
                },
                button: Button {
                    radius: 10.0,
                    hover: 0xffffff12,
                    on: None,
                },
            },
            Style::Pearl => Recipe {
                optics: Optics {
                    bevel: 80.0,
                    strength: 80.0,
                    profile: 1.5,
                    dispersion: 0.02,
                    blur: 0.9,
                    saturation: 0.75,
                    haze: 0.38,
                    rim_light: 0.9,
                    rim_shade: 0.05,
                    glow: 0.0,
                    soften: 1.0,
                },
                black_until: 0.20,
                clear_from: 0.48,
                lens_floor: 0x00000010,
                floating_lens_floor: 0x00000090,
                tint: 0x262a31,
                rim: Some(0xffffff30),
                edge: 0xffffff38,
                capsule: Capsule {
                    fill: 0x0a0b0df0,
                    edge: 0xffffff33,
                    active: 0xffffff29,
                    lens: false,
                },
                button: Button {
                    radius: 12.0,
                    hover: 0xffffff1f,
                    on: Some(0xffffff24),
                },
            },
            Style::Halo => Recipe {
                optics: Optics {
                    bevel: 75.0,
                    strength: 78.0,
                    profile: 1.1,
                    dispersion: 0.02,
                    blur: 0.4,
                    saturation: 1.35,
                    haze: 0.04,
                    rim_light: 3.2,
                    rim_shade: 0.1,
                    glow: 0.35,
                    soften: 0.9,
                },
                black_until: 0.26,
                clear_from: 0.56,
                lens_floor: 0x00000008,
                floating_lens_floor: 0x00000070,
                tint: 0x0d0a07,
                rim: Some(0xffffff70),
                edge: 0xffffff48,
                capsule: Capsule {
                    fill: 0x00000060,
                    edge: 0xffffff48,
                    active: 0xffffff40,
                    lens: true,
                },
                button: Button {
                    radius: 14.0,
                    hover: 0xffffff24,
                    on: Some(0xffffff2c),
                },
            },
            Style::Lumen => Recipe {
                optics: Optics {
                    bevel: 70.0,
                    strength: 60.0,
                    profile: 2.0,
                    dispersion: 0.12,
                    blur: 2.2,
                    saturation: 1.2,
                    haze: 0.0,
                    rim_light: 1.4,
                    rim_shade: 0.15,
                    glow: 0.9,
                    soften: 1.0,
                },
                black_until: 0.0,
                clear_from: 0.6,
                lens_floor: 0x00000078,
                floating_lens_floor: 0x000000b0,
                tint: 0x0d1c5c,
                rim: Some(0x9fc3ff60),
                edge: 0xb4d2ff40,
                capsule: Capsule {
                    fill: 0x0d1c5c90,
                    edge: 0xb4d2ff40,
                    active: 0xb4d2ff38,
                    lens: true,
                },
                button: Button {
                    radius: 18.0,
                    hover: 0xb4d2ff1f,
                    on: Some(0xb4d2ff24),
                },
            },
        }
    }
}

/// What the lens shader does with what is behind it. Lengths are logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Optics {
    /// How far in from the edge the bevel curves.
    pub bevel: f32,
    /// How far the very edge bends what is behind it.
    pub strength: f32,
    /// How the bend grows toward the edge: the power of the bevel's depth. Lower bends from
    /// further in, higher keeps the face flat and the edge sharp.
    pub profile: f32,
    /// The colour split at the edge, as a share of the bend.
    pub dispersion: f32,
    /// A multiple of the *Glass* setting's blur.
    pub blur: f32,
    pub saturation: f32,
    /// How far what is behind is paled toward white, more where it is bright: milky glass.
    pub haze: f32,
    /// The lit rim where the edge faces the light (above left).
    pub rim_light: f32,
    /// The darker inner rim on the far side.
    pub rim_shade: f32,
    /// Light the bevel focuses along an edge facing down, in the colour of what is behind.
    pub glow: f32,
    /// How round the bevel's corners are, as a share of its width: a deep bevel rounded this
    /// way bends smoothly round the corners instead of creasing from them. 0 follows the notch.
    pub soften: f32,
}

/// Everything a style sets. Colours are 0xRRGGBBAA unless said otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    pub optics: Optics,
    /// The share of a notch that stays solid black before the glass fades in.
    pub black_until: f32,
    /// The share of a notch by which the fade has reached the floor: below it the glass is as
    /// clear as the floor lets it be.
    pub clear_from: f32,
    /// The open notch's floor over the lens, and a floating window's.
    pub lens_floor: u32,
    pub floating_lens_floor: u32,
    /// The colour (0xRRGGBB) every glass fill is tinted with; the black band stays black.
    pub tint: u32,
    /// The light stroke along a notch's bottom edge, if any.
    pub rim: Option<u32>,
    /// The thin edge round a floating window.
    pub edge: u32,
    pub capsule: Capsule,
    pub button: Button,
}

impl Recipe {
    /// A floor's darkness in this style's tint.
    pub fn shade(&self, floor: u32) -> u32 {
        (self.tint << 8) | (floor & 0xff)
    }
}

/// The page capsule under the open notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    /// Its fill over glass.
    pub fill: u32,
    pub edge: u32,
    /// The pill under the page that is up.
    pub active: u32,
    /// Whether the lens bends behind it too, where the lens can reach it.
    pub lens: bool,
}

/// How a media button sits on the glass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button {
    pub radius: f32,
    /// The pill under the pointer.
    pub hover: u32,
    /// A glass pill under a mode that is on (shuffle, repeat), if the style draws one.
    pub on: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_and_unknown_ones_are_none() {
        for style in Style::ALL {
            assert_eq!(Style::from_id(style.id()), Some(style));
        }
        assert_eq!(Style::from_id("glass"), None);
        assert_eq!(Style::default(), Style::Breve);
    }

    #[test]
    fn a_shade_takes_the_tint_and_keeps_the_floor() {
        assert_eq!(Style::Breve.recipe().shade(0x00000070), 0x00000070);
        assert_eq!(Style::Lumen.recipe().shade(0x000000e0), 0x0d1c5ce0);
    }
}
