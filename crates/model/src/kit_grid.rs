//! The Kits page's grid, after Droppy's: every kit that is on, as a tile that is a whole number
//! of columns wide, in rows of at most [`COLUMNS`], and the stagger the tiles come in with when
//! the page is turned to.

use std::ops::Range;

/// One column and the gap after it. Cards are 3, 4 or 5 columns wide, so rows line up whatever
/// they hold.
pub const PITCH: f32 = 64.0;
/// Between tiles, across and down.
pub const GAP: f32 = 8.0;
/// The most columns in a row; past that a page scrolls rather than grows.
pub const COLUMNS: usize = 8;
/// How many rows the page grows to before it scrolls.
pub const VISIBLE_ROWS: usize = 2;

/// How many columns a card `width` wide needs.
pub fn span(width: f32) -> usize {
    (((width + GAP) / PITCH).ceil() as usize).max(1)
}

/// How wide a tile of `columns` is.
pub fn span_width(columns: usize) -> f32 {
    columns as f32 * PITCH - GAP
}

/// The tiles of `spans`, in order, as rows of at most `columns`: each goes on the row it fits, else
/// starts the next, so the order you set is the order you read. A tile wider than a row has one to
/// itself.
pub fn rows(spans: &[usize], columns: usize) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let mut start = 0;
    let mut used = 0;
    for (at, span) in spans.iter().enumerate() {
        if at > start && used + span > columns {
            rows.push(start..at);
            start = at;
            used = 0;
        }
        used += span;
    }
    if start < spans.len() {
        rows.push(start..spans.len());
    }
    rows
}

/// How wide the tiles of `spans` are side by side.
pub fn row_width(spans: &[usize]) -> f32 {
    span_width(spans.iter().sum())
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
    fn a_card_takes_the_columns_it_fits_in() {
        assert_eq!(span(170.0), 3);
        assert_eq!(span(184.0), 3, "exactly three columns wide");
        assert_eq!(span(185.0), 4);
        assert_eq!(span(300.0), 5);
        assert_eq!(span_width(3), 184.0);
        assert_eq!(span_width(5), 312.0);
        assert_eq!(row_width(&[5, 3]), span_width(8));
    }

    #[test]
    fn tiles_fill_rows_in_order() {
        assert_eq!(rows(&[3, 3, 4, 4, 4], 8), [0..2, 2..4, 4..5]);
        assert_eq!(rows(&[5, 3, 3], 8), [0..2, 2..3]);
        assert_eq!(rows(&[4, 4, 3], 8), [0..2, 2..3]);
        assert_eq!(rows(&[], 8), Vec::<Range<usize>>::new());
    }

    #[test]
    fn a_tile_never_jumps_back_to_fill_a_gap() {
        // The 3 would fit beside the first 4, but it comes after the 5: it stays after it.
        assert_eq!(rows(&[4, 5, 3], 8), [0..1, 1..3]);
    }

    #[test]
    fn a_tile_wider_than_the_page_has_a_row_of_its_own() {
        assert_eq!(rows(&[3, 9, 3], 8), [0..1, 1..2, 2..3]);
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
