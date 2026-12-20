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
    /// After Droppy's: an even zoom, then a band that squeezes the rest of the way into streaks up
    /// to a faint soft line with a thin light one just inside it; past the line the glass carries
    /// on a little, showing the screen a little further out, and fades into it. No tint or shadow.
    Ring,
}

const STYLES: [Style; 6] = [
    Style::Lens,
    Style::Clear,
    Style::Deep,
    Style::Seamless,
    Style::Lit,
    Style::Ring,
];

/// How the glass bends what is under it, from its middle to its rim. Lengths are shares of the
/// radius.
enum Edge {
    /// Even zoom out to `flat`, then easing `bend` of the way back to the screen's own size.
    Eased { flat: f32, bend: f32 },
    /// An even zoom, then a band from `from` to `to` that squeezes the rest of the way, so the
    /// glass meets the screen at its line. Past the line it spills `spill` of the radius further,
    /// showing the screen up to `lift` of the radius further out, and fades into it.
    Ring {
        from: f32,
        to: f32,
        lift: f32,
        spill: f32,
    },
}

/// The shadow under the glass, its lengths shares of the radius.
struct Shadow {
    /// From 0 (none) to 1.
    darkness: f32,
    /// How far down it falls.
    drop: f32,
    blur: f32,
}

/// What sets one look apart from another.
struct Glass {
    edge: Edge,
    /// How far apart red and blue land at the very edge, as a share of the distance.
    fringe: f32,
    /// The most samples of the screen one pixel averages where the edge squeezes: more blur
    /// it into streaks, one keeps it crisp.
    blend: usize,
    /// How dark the ring just inside the rim is, and how wide, as a share of the radius.
    depth: f32,
    depth_width: f32,
    /// How bright the rim is.
    rim: f32,
    /// How bright the highlight at the top left is.
    glint: f32,
    /// How dark the soft line on the edge is; a thin light line runs just inside it.
    outline: f32,
    shadow: Shadow,
}

/// One pixel of the glass, for [`Style::light`].
pub(super) struct Spot {
    /// From the middle of the glass.
    pub dx: f32,
    pub dy: f32,
    /// How far inside the glass's line; less than nothing where the glass spills past it.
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
            Style::Ring => "Ring",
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
            Style::Ring => 6,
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

    /// How many pixels the shadow or the outline reach past a glass `side` pixels across, on
    /// every side.
    pub fn margin(self, side: u32) -> u32 {
        let glass = self.glass();
        let radius = side as f32 / 2.0;
        let shadow = match glass.shadow.darkness > 0.0 {
            true => (glass.shadow.drop + glass.shadow.blur) * radius,
            false => 0.0,
        };
        let outline = match glass.outline > 0.0 {
            true => 5.0 * line_width(radius),
            false => 0.0,
        };
        let spill = self.spill() * radius;
        match spill > 0.0 {
            true => (spill + 1.0).ceil() as u32,
            false => shadow.max(outline).ceil() as u32,
        }
    }

    /// How far past its line the glass reaches, as a share of the radius.
    pub(super) fn spill(self) -> f32 {
        match self.glass().edge {
            Edge::Eased { .. } => 0.0,
            Edge::Ring { spill, .. } => spill,
        }
    }

    /// What lies around the glass at (`dx`, `dy`) from its middle, for a glass of `radius`: its
    /// shadow and the outside half of its outline, as a grey level and how much it covers.
    pub(super) fn around(self, dx: f32, dy: f32, radius: f32) -> (f32, f32) {
        let glass = self.glass();
        let shadow = &glass.shadow;
        let mut alpha = 0.0;
        if shadow.darkness > 0.0 {
            let dy = dy - shadow.drop * radius;
            let beyond = ((dx * dx + dy * dy).sqrt() - radius) / (shadow.blur * radius).max(1.0);
            alpha = shadow.darkness * (1.0 - smoother(beyond, 0.0, 1.0));
        }
        if glass.outline == 0.0 || self.spill() > 0.0 {
            return (0.0, alpha);
        }
        let beyond = ((dx * dx + dy * dy).sqrt() - radius) / line_width(radius);
        let dark = glass.outline * (-beyond * beyond).exp();
        (0.0, alpha + dark * (1.0 - alpha))
    }

    fn glass(self) -> Glass {
        match self {
            Style::Lens => Glass {
                edge: Edge::Eased {
                    flat: 0.62,
                    bend: 0.45,
                },
                fringe: 0.02,
                blend: 8,
                depth: 0.18,
                depth_width: 0.06,
                rim: 0.55,
                glint: 0.0,
                outline: 0.0,
                shadow: Shadow {
                    darkness: 0.22,
                    drop: 0.07,
                    blur: 0.23,
                },
            },
            Style::Clear => Glass {
                edge: Edge::Eased {
                    flat: 0.76,
                    bend: 0.3,
                },
                fringe: 0.0,
                blend: 8,
                depth: 0.1,
                depth_width: 0.06,
                rim: 0.45,
                glint: 0.0,
                outline: 0.0,
                shadow: Shadow {
                    darkness: 0.15,
                    drop: 0.07,
                    blur: 0.23,
                },
            },
            Style::Deep => Glass {
                edge: Edge::Eased {
                    flat: 0.5,
                    bend: 0.65,
                },
                fringe: 0.03,
                blend: 8,
                depth: 0.28,
                depth_width: 0.06,
                rim: 0.6,
                glint: 0.0,
                outline: 0.0,
                shadow: Shadow {
                    darkness: 0.3,
                    drop: 0.07,
                    blur: 0.23,
                },
            },
            Style::Seamless => Glass {
                edge: Edge::Eased {
                    flat: 0.66,
                    bend: 1.0,
                },
                fringe: 0.012,
                blend: 8,
                depth: 0.0,
                depth_width: 0.06,
                rim: 0.3,
                glint: 0.0,
                outline: 0.0,
                shadow: Shadow {
                    darkness: 0.0,
                    drop: 0.07,
                    blur: 0.23,
                },
            },
            Style::Lit => Glass {
                edge: Edge::Eased {
                    flat: 0.62,
                    bend: 0.45,
                },
                fringe: 0.015,
                blend: 8,
                depth: 0.14,
                depth_width: 0.06,
                rim: 0.75,
                glint: 0.22,
                outline: 0.0,
                shadow: Shadow {
                    darkness: 0.22,
                    drop: 0.07,
                    blur: 0.23,
                },
            },
            Style::Ring => Glass {
                edge: Edge::Ring {
                    from: 0.84,
                    to: 1.02,
                    lift: 0.045,
                    spill: 0.16,
                },
                fringe: 0.0,
                blend: 2,
                depth: 0.0,
                depth_width: 0.06,
                rim: 0.0,
                glint: 0.0,
                outline: 0.07,
                shadow: Shadow {
                    darkness: 0.0,
                    drop: 0.0,
                    blur: 0.0,
                },
            },
        }
    }

    /// How far from the pointer, on the screen, the glass shows what is `distance` from its middle.
    pub(super) fn reach(self, distance: f32, radius: f32, zoom: f32) -> f32 {
        let out = distance / radius;
        distance / zoom
            + match self.glass().edge {
                Edge::Eased { flat, bend } => {
                    (radius - radius / zoom) * bend * eased(out, flat).powi(2)
                }
                Edge::Ring {
                    from,
                    to,
                    lift,
                    spill,
                } => {
                    let past = smoother(out, 0.97, 1.05) * (1.0 - smoother(out, 1.05, 1.0 + spill));
                    (distance - distance / zoom) * smoother(out, from, to) + radius * lift * past
                }
            }
    }

    /// The most samples of the screen one pixel of the glass averages where its edge squeezes.
    pub(super) fn blend(self) -> usize {
        self.glass().blend
    }

    /// How far apart red lands outward and blue inward, as a share of the reach.
    pub(super) fn fringe(self, distance: f32, radius: f32) -> f32 {
        let glass = self.glass();
        match glass.edge {
            Edge::Eased { flat, .. } => glass.fringe * eased(distance / radius, flat).powi(2),
            Edge::Ring { .. } => 0.0,
        }
    }

    /// Light and shade on the glass at `spot`, over `color` (B, G, R).
    pub(super) fn light(self, color: &mut [f32; 3], spot: &Spot) {
        let glass = self.glass();
        // A darker ring just inside the rim gives the glass its thickness.
        let deep = 1.0 - ((spot.inside - 1.5) / (glass.depth_width * spot.radius)).clamp(0.0, 1.0);
        toward(color, 0.0, deep * glass.depth);
        let (x, y) = (spot.dx / spot.radius + 0.45, spot.dy / spot.radius + 0.5);
        let glint = (-(x * x + y * y) / (2.0 * 0.22 * 0.22)).exp() * glass.glint;
        let rim = (1.0 - (spot.inside / 1.5).clamp(0.0, 1.0)) * glass.rim;
        toward(color, 255.0, glint + rim);
        // The outline (only its inside half, where the glass ends at it), and a thin light line
        // just inside it.
        let width = line_width(spot.radius);
        let over = spot.inside / width;
        toward(color, 0.0, glass.outline * (-over * over).exp());
        let gleam = (spot.inside / width - 1.3) / 0.6;
        toward(color, 255.0, glass.outline * 0.8 * (-gleam * gleam).exp());
    }
}

/// How wide the outline's soft line is, for a glass of `radius`.
fn line_width(radius: f32) -> f32 {
    (radius * 0.03).max(1.0)
}

/// How far `out` is into the edge that starts at `flat`, from 0 there to 1 at the rim.
fn eased(out: f32, flat: f32) -> f32 {
    ((out - flat) / (1.0 - flat)).max(0.0)
}

/// 0 up to `from`, 1 from `to`, and an S between with no jump in its slope at either end.
fn smoother(out: f32, from: f32, to: f32) -> f32 {
    let t = ((out - from) / (to - from)).clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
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
        assert_eq!(Style::Lens.next(false), Style::Ring);
        for style in STYLES {
            assert_eq!(Style::numbered(style.number()), Some(style));
        }
        assert_eq!(Style::numbered(0), None);
        assert_eq!(Style::numbered(STYLES.len() + 1), None);
    }

    #[test]
    fn the_eased_looks_zoom_evenly_until_their_edge_and_bend_part_way_back() {
        let (radius, zoom) = (100.0, 2.0);
        for style in STYLES {
            let Edge::Eased { flat, .. } = style.glass().edge else {
                continue;
            };
            let flat = flat * radius;
            assert!(
                (style.reach(flat, radius, zoom) - flat / zoom).abs() < 1e-3,
                "{style:?}"
            );
            let edge = style.reach(radius, radius, zoom);
            assert!(
                edge > radius / zoom && edge < radius + 1e-3,
                "{style:?} reached {edge}"
            );
        }
        assert!((Style::Seamless.reach(radius, radius, zoom) - radius).abs() < 1e-3);
    }

    #[test]
    fn the_ring_is_even_then_squeezes_up_to_its_line_and_spills_past_it() {
        let (radius, zoom) = (100.0, 2.0);
        let reach = |at: f32| Style::Ring.reach(at, radius, zoom);
        let slope = |at: f32| reach(at + 0.5) - reach(at - 0.5);
        assert!((slope(1.0) - 1.0 / zoom).abs() < 0.01, "even in the middle");
        assert!(
            (slope(80.0) - 1.0 / zoom).abs() < 0.01,
            "and out to the band"
        );
        assert!(slope(93.0) > 3.0, "the band squeezes");
        assert!(
            (reach(radius) - radius).abs() < 1.0,
            "to meet the screen at the line"
        );
        assert!(
            reach(105.0) > 108.0,
            "past it the glass shows a little further out"
        );
        let edge = radius * (1.0 + Style::Ring.spill());
        assert!(
            (reach(edge) - edge).abs() < 1e-3,
            "then fades into the screen"
        );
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
