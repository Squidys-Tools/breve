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
    /// After Droppy's: the zoom falls off gently from the middle, then a ring near the rim squeezes
    /// in a wide band of the screen, so text streaks round the edge, and the rim shows a little
    /// past the glass, under a soft shadow all round.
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
    /// A zoom that falls off gently from the middle (`barrel` of the way by the rim), and a ring
    /// from `from` to `to` that squeezes the rest of the way, until the rim shows the screen
    /// `beyond` the radius out, as the thick edge of real glass does.
    Ring {
        barrel: f32,
        from: f32,
        to: f32,
        beyond: f32,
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
    shadow: Shadow,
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

    /// How many pixels the shadow reaches past a glass `side` pixels across, on every side.
    pub fn margin(self, side: u32) -> u32 {
        let shadow = self.glass().shadow;
        if shadow.darkness == 0.0 {
            return 0;
        }
        ((shadow.drop + shadow.blur) * side as f32 / 2.0).ceil() as u32
    }

    /// How dark the shadow is at (`dx`, `dy`) from the middle of a glass of `radius`.
    pub(super) fn shade(self, dx: f32, dy: f32, radius: f32) -> f32 {
        let shadow = self.glass().shadow;
        let dy = dy - shadow.drop * radius;
        let beyond = ((dx * dx + dy * dy).sqrt() - radius) / (shadow.blur * radius).max(1.0);
        shadow.darkness * (1.0 - smoother(beyond, 0.0, 1.0))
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
                shadow: Shadow {
                    darkness: 0.22,
                    drop: 0.07,
                    blur: 0.23,
                },
            },
            Style::Ring => Glass {
                edge: Edge::Ring {
                    barrel: 0.35,
                    from: 0.74,
                    to: 0.94,
                    beyond: 1.12,
                },
                fringe: 0.0,
                blend: 1,
                depth: 0.05,
                depth_width: 0.06,
                rim: 0.0,
                glint: 0.0,
                shadow: Shadow {
                    darkness: 0.16,
                    drop: 0.0,
                    blur: 0.1,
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
                    barrel,
                    from,
                    to,
                    beyond,
                } => {
                    (radius * beyond - radius / zoom)
                        * (barrel * out.powi(3) + (1.0 - barrel) * smoother(out, from, to))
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
    }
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
    fn the_ring_falls_off_gently_then_squeezes_to_just_past_the_glass() {
        let (radius, zoom) = (100.0, 2.0);
        let slope = |at: f32| {
            Style::Ring.reach(at + 0.5, radius, zoom) - Style::Ring.reach(at - 0.5, radius, zoom)
        };
        assert!((slope(1.0) - 1.0 / zoom).abs() < 0.01, "even in the middle");
        assert!(slope(60.0) > slope(20.0), "less zoom further out");
        assert!(slope(60.0) < 1.0, "still magnifying before the ring");
        assert!(slope(84.0) > 3.0, "the ring squeezes");
        let rim = Style::Ring.reach(radius, radius, zoom);
        assert!(
            rim > radius && rim < radius * 1.2,
            "and shows a little past the glass, {rim}"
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
