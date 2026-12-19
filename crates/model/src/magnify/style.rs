//! The looks the glass can take, to try side by side: its shape, how it bends what is under it, and
//! how its edge catches the light. Lengths are physical pixels, as `render` draws them.

/// How the glass looks and magnifies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// Even zoom across a round glass with a lit rim.
    #[default]
    Classic,
    /// Even zoom over the middle, and a thick edge that bends what is around it into view, with a
    /// fringe of colour where it bends, under a soft shadow.
    Lens,
    /// A drop of water: the most zoom at the centre, falling away to none at the edge.
    Bubble,
    /// A rounded square of crisp pixels, with a grid between them close in.
    Loupe,
}

const STYLES: [Style; 4] = [Style::Classic, Style::Lens, Style::Bubble, Style::Loupe];

/// Where the Lens stops zooming evenly and starts to bend, as a share of its radius.
const FLAT: f32 = 0.62;
/// How much of the way back to the screen's own size the Lens's edge bends.
const BEND: f32 = 0.45;
/// How far apart red and blue land at the Lens's very edge, as a share of the distance.
const FRINGE: f32 = 0.02;
/// The Loupe's corners, as a share of its side.
const LOUPE_CORNER: f32 = 0.22;
/// The Loupe draws a grid between the screen's pixels from this zoom on.
const GRID_FROM: f32 = 4.0;

/// One pixel of the glass, for [`Style::light`].
pub(super) struct Spot {
    /// From the middle of the glass.
    pub dx: f32,
    pub dy: f32,
    /// How far inside the glass's edge.
    pub inside: f32,
    pub radius: f32,
    /// Where on the screen it shows, in screen pixels.
    pub source: (f32, f32),
    pub zoom: f32,
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Classic => "Classic",
            Style::Lens => "Lens",
            Style::Bubble => "Bubble",
            Style::Loupe => "Loupe",
        }
    }

    /// Its place in the list, from 1, as the number key that picks it.
    pub fn number(self) -> usize {
        match self {
            Style::Classic => 1,
            Style::Lens => 2,
            Style::Bubble => 3,
            Style::Loupe => 4,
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

    /// The radius of the glass's corners, for a glass `side` across.
    pub fn corner(self, side: f32) -> f32 {
        match self {
            Style::Classic | Style::Lens | Style::Bubble => side / 2.0,
            Style::Loupe => side * LOUPE_CORNER,
        }
    }

    /// How dark the shadow under the glass is, from 0 (none) to 1.
    pub fn shadow(self) -> f32 {
        match self {
            Style::Classic | Style::Bubble => 0.0,
            Style::Lens => 0.35,
            Style::Loupe => 0.5,
        }
    }

    /// Whether each of the screen's pixels shows as a square of one colour, not blended.
    pub(super) fn crisp(self) -> bool {
        match self {
            Style::Classic | Style::Lens | Style::Bubble => false,
            Style::Loupe => true,
        }
    }

    /// How far from the pointer, on the screen, the glass shows what is `distance` from its middle.
    pub(super) fn reach(self, distance: f32, radius: f32, zoom: f32) -> f32 {
        let even = distance / zoom;
        let spare = radius - radius / zoom;
        match self {
            Style::Classic | Style::Loupe => even,
            // Slope 1/zoom at the centre, and the screen's own point at the edge.
            Style::Bubble => even + spare * (distance / radius).powi(3),
            Style::Lens => {
                let band = ((distance - radius * FLAT) / (radius * (1.0 - FLAT))).max(0.0);
                even + spare * BEND * band * band
            }
        }
    }

    /// How far apart red lands outward and blue inward, as a share of the reach.
    pub(super) fn fringe(self, distance: f32, radius: f32) -> f32 {
        match self {
            Style::Classic | Style::Bubble | Style::Loupe => 0.0,
            Style::Lens => {
                let band = ((distance - radius * FLAT) / (radius * (1.0 - FLAT))).max(0.0);
                FRINGE * band * band
            }
        }
    }

    /// Light and shade on the glass at `spot`, over `color` (B, G, R).
    pub(super) fn light(self, color: &mut [f32; 3], spot: &Spot) {
        let band = |width: f32| 1.0 - (spot.inside / width).clamp(0.0, 1.0);
        match self {
            Style::Classic => toward(color, 255.0, band(2.0) * 0.6),
            Style::Lens => {
                // A darker ring just inside the rim gives the glass its thickness.
                let deep = 1.0 - ((spot.inside - 1.5) / 7.0).clamp(0.0, 1.0);
                toward(color, 0.0, deep * 0.18);
                toward(color, 255.0, band(1.5) * 0.55);
            }
            Style::Bubble => {
                let (x, y) = (spot.dx / spot.radius + 0.42, spot.dy / spot.radius + 0.48);
                let glint = (-(x * x + y * y) / (2.0 * 0.26 * 0.26)).exp();
                let edge = (1.0 - spot.inside / spot.radius).clamp(0.0, 1.0).powi(8);
                toward(color, 0.0, edge * 0.2);
                toward(color, 255.0, glint * 0.32 + band(1.0) * 0.3);
            }
            Style::Loupe => {
                if spot.zoom >= GRID_FROM {
                    let line = |at: f32| {
                        let fraction = at - at.floor();
                        fraction.min(1.0 - fraction) * spot.zoom < 0.5
                    };
                    if line(spot.source.0) || line(spot.source.1) {
                        // Darker over light pixels and lighter over dark ones, so it shows on both.
                        let light = color.iter().sum::<f32>() / 3.0 > 110.0;
                        toward(color, if light { 0.0 } else { 255.0 }, 0.16);
                    }
                }
                toward(color, 255.0, band(4.0) * 0.3);
                toward(color, 26.0, band(3.0) * 0.9);
            }
        }
    }
}

fn toward(color: &mut [f32; 3], target: f32, amount: f32) {
    for channel in color {
        *channel += (target - *channel) * amount;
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
        assert_eq!(Style::Classic.next(false), Style::Loupe);
        for style in STYLES {
            assert_eq!(Style::numbered(style.number()), Some(style));
        }
        assert_eq!(Style::numbered(0), None);
        assert_eq!(Style::numbered(5), None);
    }

    #[test]
    fn the_lens_zooms_evenly_until_its_edge_and_the_bubble_meets_the_screen() {
        let (radius, zoom) = (100.0, 2.0);
        assert_eq!(Style::Lens.reach(50.0, radius, zoom), 25.0);
        assert_eq!(Style::Lens.reach(62.0, radius, zoom), 31.0);
        let edge = Style::Lens.reach(radius, radius, zoom);
        assert!(
            edge > 60.0 && edge < radius,
            "the Lens's edge bends part way, to {edge}"
        );
        assert!((Style::Bubble.reach(radius, radius, zoom) - radius).abs() < 1e-3);
        assert_eq!(Style::Classic.reach(radius, radius, zoom), 50.0);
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
