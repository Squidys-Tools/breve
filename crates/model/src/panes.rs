//! The screen in small as four panes of glass round a round one, and the outline of a drop that
//! fills a part of it. Pixels from the middle.

use crate::petal::{HELD, joined};

/// How close the drop comes over the middle before it gives it up and covers it.
const COVERS: f32 = 8.0;
/// Rays the outline is found with, and how near a bend its corners are close together.
const RAYS: usize = 360;
const NEAR: f32 = 10.0;

#[derive(Clone, Copy, Debug)]
pub struct Panes {
    /// Half the whole's width and height, and half the gap between two panes.
    pub half: (f32, f32),
    pub half_gap: f32,
    pub corner: f32,
    /// The middle one's radius.
    pub middle: f32,
}

impl Panes {
    /// The outline of a drop over the part from left, top, right to bottom, as shares of the
    /// whole. It goes round the middle as the panes do, unless it covers it.
    pub fn drop(&self, part: [f32; 4]) -> Vec<(f32, f32)> {
        let [left, top, right, bottom] = part;
        // A side inside the whole stops at the gap; one at its edge has none to leave.
        let side = |at: f32, half: f32, gap: f32| {
            let inside = (at.min(1.0 - at) * 10.0).clamp(0.0, 1.0);
            (2.0 * at - 1.0) * half + gap * inside
        };
        let (left, right) = (
            side(left, self.half.0, self.half_gap),
            side(right, self.half.0, -self.half_gap),
        );
        let (top, bottom) = (
            side(top, self.half.1, self.half_gap),
            side(bottom, self.half.1, -self.half_gap),
        );
        let centre = ((left + right) / 2.0, (top + bottom) / 2.0);
        // A hair over the panes, which would show round it.
        let half = (
            ((right - left) / 2.0).max(2.0) + 0.5,
            ((bottom - top) / 2.0).max(2.0) + 0.5,
        );
        let corner = self.corner.min(half.0).min(half.1);
        let over = (half.0 - centre.0.abs()).min(half.1 - centre.1.abs());
        let round = self.middle + 2.0 * self.half_gap - 0.5;
        let bite = round * (1.0 - (over / COVERS).clamp(0.0, 1.0));
        let bite = if bite > over { bite } else { 0.0 };
        let distance = |(x, y): (f32, f32)| {
            let q = (
                (x - centre.0).abs() - half.0 + corner,
                (y - centre.1).abs() - half.1 + corner,
            );
            let outside = q.0.max(0.0).hypot(q.1.max(0.0)) + q.0.max(q.1).min(0.0) - corner;
            match bite > 0.0 {
                true => -joined(-outside, x.hypot(y) - bite, corner * 0.9),
                false => outside,
            }
        };
        // Rays go out from beside the middle, halfway to the far side: from the part's own centre,
        // some of what is round the middle is hidden behind it.
        let (across, down) = (half.0 - centre.0.abs(), half.1 - centre.1.abs());
        let halfway = |centre: f32, half: f32| centre.signum() * (bite + centre.abs() + half) / 2.0;
        let beside = |centre: f32, half: f32| {
            let room = half - corner;
            0.0_f32.clamp(centre - room, centre + room)
        };
        let from = if bite <= 0.0 || across.max(down) <= 0.0 {
            centre
        } else if across < down {
            (halfway(centre.0, half.0), beside(centre.1, half.1))
        } else {
            (beside(centre.0, half.0), halfway(centre.1, half.1))
        };
        let reach = 2.0 * half.0.hypot(half.1);
        let outline: Vec<_> = (0..RAYS)
            .map(|ray| {
                let (sin, cos) = (ray as f32 / RAYS as f32 * std::f32::consts::TAU).sin_cos();
                let at = |out: f32| (from.0 + sin * out, from.1 - cos * out);
                let (mut near, mut far) = (0.0, reach);
                for _ in 0..18 {
                    let out = (near + far) / 2.0;
                    match distance(at(out)) < 0.0 {
                        true => near = out,
                        false => far = out,
                    }
                }
                at((near + far) / 2.0)
            })
            .collect();
        spaced(&outline)
    }
}

/// `outline` in as many corners as a glass takes, closer together where it bends.
fn spaced(outline: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let count = outline.len();
    let at = |index: usize| outline[index % count];
    let long = |index: usize| {
        let (one, other) = (at(index), at(index + 1));
        (other.0 - one.0).hypot(other.1 - one.1)
    };
    let bends = |index: usize| {
        let (one, two, three) = (at(index + count - 2), at(index), at(index + 2));
        let (a, b) = (
            (two.0 - one.0, two.1 - one.1),
            (three.0 - two.0, three.1 - two.1),
        );
        let turn = (a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1);
        turn.abs() > 0.02 * a.0.hypot(a.1)
    };
    let bent: Vec<_> = (0..count).map(bends).collect();
    let weights: Vec<_> = (0..count)
        .map(|index| {
            let reaches = |step: fn(usize, usize, usize) -> usize| {
                let mut gone = 0.0;
                (0..count)
                    .map(|by| step(index, by, count))
                    .take_while(|&at| {
                        gone += long(at);
                        gone < NEAR + long(at)
                    })
                    .any(|at| bent[at])
            };
            let near = reaches(|at, by, count| (at + by) % count)
                || reaches(|at, by, count| (at + count - by) % count);
            long(index) * if near { 8.0 } else { 1.0 }
        })
        .collect();
    let step = weights.iter().sum::<f32>() / HELD as f32;
    let mut spaced = Vec::with_capacity(HELD);
    let mut gone = 0.0;
    for (index, weight) in weights.iter().enumerate() {
        while spaced.len() < HELD && spaced.len() as f32 * step <= gone + weight {
            let along = (spaced.len() as f32 * step - gone) / weight.max(1e-6);
            let (one, other) = (at(index), at(index + 1));
            spaced.push((
                one.0 + (other.0 - one.0) * along,
                one.1 + (other.1 - one.1) * along,
            ));
        }
        gone += weight;
    }
    spaced
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANES: Panes = Panes {
        half: (104.0, 58.0),
        half_gap: 2.0,
        corner: 14.0,
        middle: 22.0,
    };

    #[test]
    fn a_half_goes_round_the_middle_and_the_whole_covers_it() {
        let half = PANES.drop([0.0, 0.0, 0.5, 1.0]);
        assert!(half.iter().all(|at| at.0.hypot(at.1) > 23.0 && at.0 < 0.0));
        let left = half.iter().map(|at| at.0).fold(0.0, f32::min);
        assert!((left + 104.5).abs() < 0.1, "{left}");
        let whole = PANES.drop([0.0, 0.0, 1.0, 1.0]);
        assert!(whole.iter().all(|at| at.0.hypot(at.1) > 57.0));
    }

    #[test]
    fn it_is_round_at_every_place() {
        for to in [1.0 / 3.0, 0.5, 2.0 / 3.0, 1.0] {
            for part in [
                [0.0, 0.0, to, 1.0],
                [0.0, 0.0, 1.0, to],
                [0.5, 0.0, 1.0, 0.5],
            ] {
                let outline = PANES.drop(part);
                assert_eq!(outline.len(), HELD);
                for index in 0..HELD {
                    let at = |by: usize| outline[(index + by) % HELD];
                    let (a, b) = (
                        (at(1).0 - at(0).0, at(1).1 - at(0).1),
                        (at(2).0 - at(1).0, at(2).1 - at(1).1),
                    );
                    let turn = (a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1);
                    assert!(turn.abs() < 0.6, "{part:?} turns {turn} at {:?}", at(1));
                }
            }
        }
    }
}
