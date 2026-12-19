//! The looks the glass can take, to try side by side: all of them a round lens that zooms evenly
//! over its middle and bends what is around it at its edge, told apart by how wide and strong that
//! edge is, how much colour it splits, and how it catches the light. Lengths are physical pixels,
//! as `render` draws them.

/// How the glass looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// A thick edge that bends what is around it into view, with a fringe of colour, a darker ring
    /// inside the rim and a soft shadow.
    #[default]
    Lens,
    /// A thinner edge that bends gently, with no fringe of colour and a lighter shadow.
    Clear,
    /// A wider edge that bends harder, with more colour and a deeper shadow.
    Deep,
    /// An edge that bends all the way back to the screen's own size, so it meets what is around
    /// it, with no shadow.
    Seamless,
    /// The Lens with a highlight at the top left and a brighter rim.
    Lit,
    /// After Droppy's: even zoom almost to the rim, where a thin band squeezes a wide ring of the
    /// screen around it, under a frosted edge and a soft light halo.
    Halo,
}

const STYLES: [Style; 6] = [
    Style::Lens,
    Style::Clear,
    Style::Deep,
    Style::Seamless,
    Style::Lit,
    Style::Halo,
];

/// What sets one look apart from another.
struct Glass {
    /// Where the zoom stops being even and the edge starts to bend, as a share of the radius.
    flat: f32,
    /// How much of the way back to the screen's own size the very edge bends; past 1 it shows
    /// what lies beyond the glass.
    bend: f32,
    /// How far apart red and blue land at the very edge, as a share of the distance.
    fringe: f32,
    /// How dark the ring just inside the rim is.
    depth: f32,
    /// How bright the rim is.
    rim: f32,
    /// How bright the highlight at the top left is.
    glint: f32,
    /// How much the bending edge is whitened, as if frosted.
    frost: f32,
    /// How dark the shadow under the glass is.
    shadow: f32,
    /// How bright the light halo around the glass is.
    halo: f32,
}

/// One pixel of the glass, for [`Style::light`].
pub(super) struct Spot {
    /// From the middle of the glass.
    pub dx: f32,
    pub dy: f32,
    /// How far inside the glass's edge.
    pub inside: f32,
    pub radius: f32,
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Lens => "Lens",
            Style::Clear => "Clear",
            Style::Deep => "Deep",
            Style::Seamless => "Seamless",
            Style::Lit => "Lit",
            Style::Halo => "Halo",
        }
    }

    /// Its place in the list, from 1, as the number key that picks it.
    pub fn number(self) -> usize {
        match self {
            Style::Lens => 1,
            Style::Clear => 2,
            Style::Deep => 3,
            Style::Seamless => 4,
            Style::Lit => 5,
            Style::Halo => 6,
        }
    }

    pub fn numbered(number: usize) -> Option<Style> {
        STYLES.get(number.checked_sub(1)?).copied()
    }

    pub fn count() -> usize {
        STYLES.len()
    }

    /// The next look, or the one before; round past either end.
    pub fn next(self, forward: bool) -> Style {
        let count = STYLES.len();
        let at = self.number() - 1;
        let to = if forward { at + 1 } else { at + count - 1 };
        STYLES[to % count]
    }

    /// How dark the shadow under the glass is, from 0 (none) to 1.
    pub fn shadow(self) -> f32 {
        self.glass().shadow
    }

    /// How bright the light halo around the glass is, from 0 (none) to 1.
    pub fn halo(self) -> f32 {
        self.glass().halo
    }

    fn glass(self) -> Glass {
        match self {
            Style::Lens => Glass {
                flat: 0.62,
                bend: 0.45,
                fringe: 0.02,
                depth: 0.18,
                rim: 0.55,
                glint: 0.0,
                frost: 0.0,
                shadow: 0.35,
                halo: 0.0,
            },
            Style::Clear => Glass {
                flat: 0.76,
                bend: 0.3,
                fringe: 0.0,
                depth: 0.1,
                rim: 0.45,
                glint: 0.0,
                frost: 0.0,
                shadow: 0.25,
                halo: 0.0,
            },
            Style::Deep => Glass {
                flat: 0.5,
                bend: 0.65,
                fringe: 0.03,
                depth: 0.28,
                rim: 0.6,
                glint: 0.0,
                frost: 0.0,
                shadow: 0.5,
                halo: 0.0,
            },
            Style::Seamless => Glass {
                flat: 0.66,
                bend: 1.0,
                fringe: 0.012,
                depth: 0.0,
                rim: 0.3,
                glint: 0.0,
                frost: 0.0,
                shadow: 0.0,
                halo: 0.0,
            },
            Style::Lit => Glass {
                flat: 0.62,
                bend: 0.45,
                fringe: 0.015,
                depth: 0.14,
                rim: 0.75,
                glint: 0.22,
                frost: 0.0,
                shadow: 0.35,
                halo: 0.0,
            },
            Style::Halo => Glass {
                flat: 0.8,
                bend: 2.2,
                fringe: 0.0,
                depth: 0.06,
                rim: 0.4,
                glint: 0.0,
                frost: 0.14,
                shadow: 0.18,
                halo: 0.22,
            },
        }
    }

    /// How far into the bending edge `distance` is, from 0 where it starts to 1 at the rim.
    fn band(glass: &Glass, distance: f32, radius: f32) -> f32 {
        ((distance - radius * glass.flat) / (radius * (1.0 - glass.flat))).max(0.0)
    }

    /// How far from the pointer, on the screen, the glass shows what is `distance` from its middle.
    pub(super) fn reach(self, distance: f32, radius: f32, zoom: f32) -> f32 {
        let glass = self.glass();
        let band = Self::band(&glass, distance, radius);
        // Even (slope 1/zoom) up to the edge, then easing towards the screen's own point.
        distance / zoom + (radius - radius / zoom) * glass.bend * band * band
    }

    /// How far apart red lands outward and blue inward, as a share of the reach.
    pub(super) fn fringe(self, distance: f32, radius: f32) -> f32 {
        let glass = self.glass();
        let band = Self::band(&glass, distance, radius);
        glass.fringe * band * band
    }

    /// Light and shade on the glass at `spot`, over `color` (B, G, R).
    pub(super) fn light(self, color: &mut [f32; 3], spot: &Spot) {
        let glass = self.glass();
        // A darker ring just inside the rim gives the glass its thickness.
        let deep = 1.0 - ((spot.inside - 1.5) / 7.0).clamp(0.0, 1.0);
        toward(color, 0.0, deep * glass.depth);
        let (x, y) = (spot.dx / spot.radius + 0.45, spot.dy / spot.radius + 0.5);
        let glint = (-(x * x + y * y) / (2.0 * 0.22 * 0.22)).exp() * glass.glint;
        let rim = (1.0 - (spot.inside / 1.5).clamp(0.0, 1.0)) * glass.rim;
        let frost = Self::band(&glass, spot.radius - spot.inside, spot.radius).sqrt() * glass.frost;
        toward(color, 255.0, glint + rim + frost);
    }
}

fn toward(color: &mut [f32; 3], target: f32, amount: f32) {
    for channel in color {
        *channel += (target - *channel) * amount.min(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_looks_go_round_both_ways_and_by_number() {
        let mut style = Style::default();
        for _ in 0..Style::count() {
            style = style.next(true);
        }
        assert_eq!(style, Style::default());
        assert_eq!(Style::Lens.next(false), Style::Halo);
        for style in STYLES {
            assert_eq!(Style::numbered(style.number()), Some(style));
        }
        assert_eq!(Style::numbered(0), None);
        assert_eq!(Style::numbered(STYLES.len() + 1), None);
    }

    #[test]
    fn each_look_zooms_evenly_until_its_edge_where_seamless_meets_the_screen_and_halo_passes_it() {
        let (radius, zoom) = (100.0, 2.0);
        for style in STYLES {
            let flat = style.glass().flat * radius;
            assert!(
                (style.reach(flat, radius, zoom) - flat / zoom).abs() < 1e-3,
                "{style:?}"
            );
            let edge = style.reach(radius, radius, zoom);
            let beyond = style == Style::Halo;
            assert!(
                edge > radius / zoom && (beyond || edge < radius + 1e-3),
                "{style:?} reached {edge}"
            );
        }
        assert!(
            Style::Halo.reach(radius, radius, zoom) > radius * 1.5,
            "Halo shows past its rim"
        );
        assert!((Style::Seamless.reach(radius, radius, zoom) - radius).abs() < 1e-3);
    }

    #[test]
    fn the_reach_never_turns_back() {
        for style in STYLES {
            let mut last = 0.0;
            for step in 1..=100 {
                let reach = style.reach(step as f32, 100.0, 8.0);
                assert!(reach > last, "{style:?} at {step}");
                last = reach;
            }
        }
    }
}
