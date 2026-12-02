//! The Widgets page's grid, after Droppy's: every widget that is on, as tiles in rows no wider
//! than the page allows, and the stagger the tiles come in with when the page is turned to.

use std::ops::Range;

/// The tiles of `widths`, in order, as rows no wider than `max` with `gap` between tiles. As few
/// rows as greedy filling needs, but evened out, so four tiles sit two and two rather than three
/// and one. A tile wider than `max` has a row to itself.
pub fn rows(widths: &[f32], max: f32, gap: f32) -> Vec<Range<usize>> {
    let greedy = greedy(widths, max, gap);
    let count = greedy.len();
    if count < 2 {
        return greedy;
    }
    let per_row = widths.len().div_ceil(count);
    let even: Vec<_> = (0..widths.len())
        .step_by(per_row)
        .map(|start| start..(start + per_row).min(widths.len()))
        .collect();
    let fits = |row: &Range<usize>| row.len() == 1 || width(&widths[row.clone()], gap) <= max;
    if even.len() == count && even.iter().all(fits) {
        even
    } else {
        greedy
    }
}

/// How wide tiles of `widths` are side by side, `gap` apart.
pub fn width(widths: &[f32], gap: f32) -> f32 {
    widths.iter().sum::<f32>() + widths.len().saturating_sub(1) as f32 * gap
}

fn greedy(widths: &[f32], max: f32, gap: f32) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let mut start = 0;
    let mut used = 0.0;
    for (at, w) in widths.iter().enumerate() {
        if at > start && used + gap + w > max {
            rows.push(start..at);
            start = at;
            used = 0.0;
        }
        used += if at > start { gap + w } else { *w };
    }
    if start < widths.len() {
        rows.push(start..widths.len());
    }
    rows
}

/// Each tile starts this much of the reveal after the one before it, at most.
const STAGGER: f32 = 0.12;
/// The whole stagger takes at most this much of the reveal, however many tiles there are.
const SPREAD: f32 = 0.5;

/// How far tile `index` of `count` has come in, 0 to 1, when the page's reveal is at `reveal` (0
/// as the page turns, 1 once it has landed). Each tile starts a little after the one before and
/// the last lands with the reveal; a spring carrying the reveal past 1 carries every tile with it.
pub fn entrance(reveal: f32, index: usize, count: usize) -> f32 {
    let later = count.saturating_sub(1) as f32;
    let step = if later > 0.0 {
        STAGGER.min(SPREAD / later)
    } else {
        0.0
    };
    let span = 1.0 - step * later;
    let come = ((reveal.min(1.0) - step * index as f32) / span).clamp(0.0, 1.0);
    come + (reveal - 1.0).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_fill_rows_and_even_them_out() {
        let tiles = [200.0; 4];
        assert_eq!(rows(&tiles, 700.0, 10.0), [0..2, 2..4], "two and two");
        assert_eq!(rows(&tiles[..3], 700.0, 10.0).len(), 1, "three fit in one");
        assert_eq!(rows(&[200.0; 5], 700.0, 10.0), [0..3, 3..5]);
        assert_eq!(rows(&[], 700.0, 10.0), Vec::<Range<usize>>::new());
    }

    #[test]
    fn evening_out_never_makes_a_row_too_wide() {
        // Three to a row would push the wide one onto a row it overflows; greedy rows stand.
        let tiles = [100.0, 100.0, 100.0, 100.0, 600.0];
        assert_eq!(rows(&tiles, 700.0, 10.0), [0..4, 4..5]);
        let tiles = [100.0, 100.0, 450.0, 100.0];
        let packed = rows(&tiles, 700.0, 10.0);
        assert_eq!(packed, [0..2, 2..4], "evened out where it fits");
        for row in &packed {
            assert!(width(&tiles[row.clone()], 10.0) <= 700.0, "{row:?}");
        }
    }

    #[test]
    fn a_tile_wider_than_the_page_has_a_row_of_its_own() {
        assert_eq!(
            rows(&[100.0, 900.0, 100.0], 700.0, 10.0),
            [0..1, 1..2, 2..3]
        );
        assert_eq!(width(&[100.0, 200.0], 10.0), 310.0);
    }

    #[test]
    fn tiles_come_in_one_after_another_and_none_goes_past_its_place() {
        let count = 6;
        assert_eq!(entrance(0.0, 0, count), 0.0);
        let half: Vec<_> = (0..count).map(|i| entrance(0.5, i, count)).collect();
        assert!(
            half.windows(2)
                .all(|pair| pair[0] > pair[1] || pair[1] == 0.0),
            "each a little behind the one before: {half:?}"
        );
        for reveal in [0.3, 0.6, 0.9] {
            for index in 0..count {
                assert!(entrance(reveal, index, count) <= 1.0, "{reveal} {index}");
            }
        }
        for index in 0..count {
            assert!((entrance(1.0, index, count) - 1.0).abs() < 1e-5);
        }
        assert!(
            entrance(1.04, count - 1, count) > 1.0,
            "an overshoot carries them"
        );
        assert!(
            (entrance(1.0, 0, 1) - 1.0).abs() < 1e-5,
            "one tile, no stagger"
        );
    }
}
