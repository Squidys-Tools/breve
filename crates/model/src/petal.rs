//! The shape of a ring's petal, and of the drop of glass that flows out of the ring's middle into
//! one.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// A petal's shape: the part of a band between two radii that a sector takes, its corners rounded
/// and its straight sides half a gap in from the sector's, so gaps are even all the way out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wedge {
    /// Radians clockwise from the top.
    pub from: f32,
    pub to: f32,
    pub inner: f32,
    pub outer: f32,
    pub half_gap: f32,
    pub corner: f32,
}

/// Sides each round corner, the outer arc and the inner one are drawn with at most: under the 64
/// corners a glass takes in all.
const CORNER_SIDES: usize = 6;
const OUTER_SIDES: usize = 22;
const INNER_SIDES: usize = 12;

impl Wedge {
    /// The same shape `by` larger on every side.
    pub fn grown(self, by: f32) -> Self {
        Self {
            inner: self.inner - by,
            outer: self.outer + by,
            half_gap: self.half_gap - by,
            corner: self.corner + by,
            ..self
        }
    }

    /// Its outline as a polygon round the ring's centre (x right, y down), clockwise.
    pub fn outline(self) -> Vec<(f32, f32)> {
        let half = ((self.to - self.from) / 2.0).clamp(0.0, PI);
        let middle = (self.from + self.to) / 2.0;
        let most = self.corner.min((self.outer - self.inner) / 2.0).max(0.5);
        let sine = if half < FRAC_PI_2 { half.sin() } else { 1.0 };
        // A round inner corner has to fit the narrow end.
        let fits = (self.inner * sine - self.half_gap) / (1.0 - sine).max(0.001);
        let small = most.min(fits.max(0.5));
        // How far round the middle of the circle in a corner is, that far out.
        let round_to = |out: f32, radius: f32| {
            (half - ((self.half_gap + radius) / out).clamp(-1.0, 1.0).asin()).max(0.0)
        };
        let far = (self.outer - most, round_to(self.outer - most, most));
        let near = (self.inner + small, round_to(self.inner + small, small));
        let side = half + FRAC_PI_2;
        let mut right = Vec::with_capacity(32);
        // From the top of the middle round to the bottom of it, `angle` from the middle.
        let arc = |out: f32, to: f32, sides: usize| {
            (0..=sides / 2).map(move |at| polar(out, to * at as f32 / (sides / 2) as f32))
        };
        let corner = |(out, angle): (f32, f32), radius: f32, from: f32, to: f32| {
            let centre = polar(out, angle);
            (1..=CORNER_SIDES).map(move |at| {
                let turn = polar(radius, from + (to - from) * at as f32 / CORNER_SIDES as f32);
                (centre.0 + turn.0, centre.1 + turn.1)
            })
        };
        right.extend(arc(self.outer, far.1, OUTER_SIDES));
        right.extend(corner(far, most, far.1, side));
        right.extend(corner(near, small, side, near.1 + PI));
        let under: Vec<_> = arc(self.inner, near.1, INNER_SIDES).collect();
        right.extend(under.into_iter().rev().skip(1));
        // The left side is the right one mirrored, less the two points on the middle.
        let left = (right[1..right.len() - 1].iter().rev()).map(|&(x, y)| (-x, y));
        let (sin, cos) = middle.sin_cos();
        (right.iter().copied().chain(left))
            .map(|(x, y)| (x * cos - y * sin, x * sin + y * cos))
            .collect()
    }
}

/// `out` from the centre at `angle`, clockwise from the top.
pub fn polar(out: f32, angle: f32) -> (f32, f32) {
    (out * angle.sin(), -out * angle.cos())
}

/// Corners a flowing outline has, evenly apart so that it is as round everywhere: what a glass takes.
const FLOWING: usize = 64;

/// `wedge`'s outline on its way out of the ring's middle, where it is a circle of radius `drop`: how
/// far out its inner side is and how far its outer one, 0 to 1. The one ahead of the other
/// stretches it, as a drop is drawn out.
pub fn flowing(wedge: Wedge, drop: f32, (inner, outer): (f32, f32)) -> Vec<(f32, f32)> {
    let outline = wedge.outline();
    if inner == 1.0 && outer == 1.0 {
        return outline;
    }
    let middle = (wedge.from + wedge.to) / 2.0;
    (evenly(&outline, FLOWING).into_iter().enumerate())
        .map(|(at, (x, y))| {
            // The outline starts at its outer middle, so that is the circle's side nearest to it.
            let round = at as f32 / FLOWING as f32 * TAU;
            let start = polar(drop, middle + round);
            let ahead = (1.0 + round.cos()) / 2.0;
            let out = inner + (outer - inner) * ahead;
            (start.0 + (x - start.0) * out, start.1 + (y - start.1) * out)
        })
        .collect()
}

/// `count` points along a polygon's sides, evenly apart from its first corner.
fn evenly(outline: &[(f32, f32)], count: usize) -> Vec<(f32, f32)> {
    let sides = || outline.iter().zip(outline.iter().cycle().skip(1));
    let length = |from: &(f32, f32), to: &(f32, f32)| (to.0 - from.0).hypot(to.1 - from.1);
    let whole: f32 = sides().map(|(from, to)| length(from, to)).sum();
    let mut points = Vec::with_capacity(count);
    let mut gone = 0.0;
    for (from, to) in sides() {
        let side = length(from, to);
        while points.len() < count && points.len() as f32 / count as f32 * whole <= gone + side {
            let along = points.len() as f32 / count as f32 * whole - gone;
            let part = (along / side.max(0.001)).clamp(0.0, 1.0);
            points.push((
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            ));
        }
        gone += side;
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring_menu::{middle, sector_at};

    const BAND: (f32, f32) = (52.0, 112.0);

    #[test]
    fn a_petal_is_a_short_outline_inside_its_sector_and_band() {
        for count in 2..=10 {
            for index in 0..count {
                let width = TAU / count as f32;
                let from = middle(index, count) - width / 2.0;
                let wedge = Wedge {
                    from,
                    to: from + width,
                    inner: BAND.0,
                    outer: BAND.1,
                    half_gap: 3.0,
                    corner: 14.0,
                };
                let outline = wedge.outline();
                assert!(outline.len() <= 64, "{} for {count}", outline.len());
                for point in outline {
                    let out = point.0.hypot(point.1);
                    assert!((BAND.0 - 0.6..=BAND.1 + 0.1).contains(&out), "{out}");
                    let band = (0.0, 999.0);
                    assert_eq!(sector_at(point, count, band), Some(index), "of {count}");
                }
            }
        }
    }

    #[test]
    fn a_petal_flows_out_of_a_circle_in_the_middle() {
        let wedge = Wedge {
            from: 1.0,
            to: 2.0,
            inner: BAND.0,
            outer: BAND.1,
            half_gap: 3.0,
            corner: 14.0,
        };
        let resting = flowing(wedge, 40.0, (0.0, 0.0));
        assert_eq!(resting.len(), FLOWING);
        for (at, (x, y)) in resting.iter().enumerate() {
            assert!((x.hypot(*y) - 40.0).abs() < 0.01, "not on the circle");
            let next = resting[(at + 1) % FLOWING];
            let side = (next.0 - x).hypot(next.1 - y);
            assert!(side < 4.1, "a flat side of {side}");
        }
        assert_eq!(flowing(wedge, 40.0, (1.0, 1.0)), wedge.outline());

        // How far it reaches toward the petal and away from it.
        let reach = |out| {
            let toward = polar(1.0, 1.5);
            (flowing(wedge, 40.0, out).into_iter())
                .map(|(x, y)| x * toward.0 + y * toward.1)
                .fold((f32::MAX, f32::MIN), |(least, most), at| {
                    (least.min(at), most.max(at))
                })
        };
        let (back, front) = reach((0.2, 0.8));
        assert!(front > 90.0, "its outer side lags: {front}");
        assert!(back < -15.0, "its inner side has left: {back}");
    }
}
