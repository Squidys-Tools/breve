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
    /// A thick lens: the deepest bend, from far in, sharp, with a strong colour split, a short
    /// black band and a nearly clear bottom. No rim, and plain glyphs on the glass.
    Deep,
    /// Milky glass: a deep bend under a soft blur and a white haze that pales what is behind,
    /// an opaque dark page capsule, and glass pills under the buttons that are on.
    Pearl,
    /// Clear glass with a bright lit rim, a long fade out of the black, a glass page capsule that
    /// bends too, and rounded-square glass pills under the buttons.
    Halo,
    /// Smoked sapphire: a crisp slab whose bevel focuses light into a glow along its bottom
    /// edge, a cool tint and rim, and round glass pills.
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
                },
                black_until: 0.45,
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
                    bevel: 56.0,
                    strength: 72.0,
                    profile: 1.6,
                    dispersion: 0.15,
                    blur: 0.3,
                    saturation: 1.2,
                    haze: 0.0,
                    rim_light: 0.35,
                    rim_shade: 0.35,
                    glow: 0.0,
                },
                black_until: 0.30,
                lens_floor: 0x00000010,
                floating_lens_floor: 0x00000080,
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
                    bevel: 56.0,
                    strength: 60.0,
                    profile: 1.8,
                    dispersion: 0.06,
                    blur: 1.8,
                    saturation: 1.1,
                    haze: 0.22,
                    rim_light: 0.8,
                    rim_shade: 0.08,
                    glow: 0.0,
                },
                black_until: 0.32,
                lens_floor: 0x00000018,
                floating_lens_floor: 0x00000070,
                tint: 0x000000,
                rim: Some(0xffffff22),
                edge: 0xffffff2a,
                capsule: Capsule {
                    fill: 0x000000eb,
                    edge: 0xffffff33,
                    active: 0xffffff29,
                    lens: false,
                },
                button: Button {
                    radius: 12.0,
                    hover: 0xffffff1f,
                    on: Some(0xffffff1a),
                },
            },
            Style::Halo => Recipe {
                optics: Optics {
                    bevel: 46.0,
                    strength: 52.0,
                    profile: 2.2,
                    dispersion: 0.11,
                    blur: 0.6,
                    saturation: 1.3,
                    haze: 0.05,
                    rim_light: 1.8,
                    rim_shade: 0.12,
                    glow: 0.0,
                },
                black_until: 0.40,
                lens_floor: 0x00000020,
                floating_lens_floor: 0x00000080,
                tint: 0x000000,
                rim: Some(0xffffff5c),
                edge: 0xffffff38,
                capsule: Capsule {
                    fill: 0x00000070,
                    edge: 0xffffff38,
                    active: 0xffffff38,
                    lens: true,
                },
                button: Button {
                    radius: 14.0,
                    hover: 0xffffff24,
                    on: Some(0xffffff24),
                },
            },
            Style::Lumen => Recipe {
                optics: Optics {
                    bevel: 40.0,
                    strength: 42.0,
                    profile: 2.4,
                    dispersion: 0.14,
                    blur: 0.9,
                    saturation: 1.25,
                    haze: 0.0,
                    rim_light: 0.6,
                    rim_shade: 0.2,
                    glow: 0.55,
                },
                black_until: 0.42,
                lens_floor: 0x00000048,
                floating_lens_floor: 0x00000098,
                tint: 0x0b1430,
                rim: Some(0x9fc3ff40),
                edge: 0xb4d2ff30,
                capsule: Capsule {
                    fill: 0x0b1430a0,
                    edge: 0xb4d2ff30,
                    active: 0xb4d2ff30,
                    lens: true,
                },
                button: Button {
                    radius: 18.0,
                    hover: 0xb4d2ff1f,
                    on: Some(0xb4d2ff1a),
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
}

/// Everything a style sets. Colours are 0xRRGGBBAA unless said otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    pub optics: Optics,
    /// The share of a notch that stays solid black before the glass fades in.
    pub black_until: f32,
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
        assert_eq!(Style::Lumen.recipe().shade(0x000000e0), 0x0b1430e0);
    }
}
