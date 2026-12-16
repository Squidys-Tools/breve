//! The Kits page's strip, after niri's scrollable tiling: every kit that is on, as a tile that is a
//! whole number of columns wide, in columns of up to [`STACK`] tiles laid side by side on a strip
//! that scrolls sideways, and the stagger the tiles come in with when the page is turned to.

use std::ops::Range;

/// One grid column and the gap after it. Cards are 3, 4 or 5 grid columns wide, so tiles line up
/// whatever they hold.
pub const PITCH: f32 = 64.0;
/// Between tiles, across and down.
pub const GAP: f32 = 8.0;
/// The most grid columns the page shows at once; past that the strip scrolls rather than grows.
pub const COLUMNS: usize = 8;
/// The most tiles stacked in one column of the strip.
pub const STACK: usize = 2;

/// How many grid columns a card `width` wide needs.
pub fn span(width: f32) -> usize {
    (((width + GAP) / PITCH).ceil() as usize).max(1)
}

/// How wide a tile of `columns` is.
pub fn span_width(columns: usize) -> f32 {
    columns as f32 * PITCH - GAP
}

/// The tiles of `spans`, in order, as the strip's columns. When they all fit side by side in
/// `fit` grid columns, each has a column to itself; otherwise each column stacks [`STACK`] of them,
/// top to bottom, and the columns run on to the right, so the order you set is the order you read.
pub fn columns(spans: &[usize], fit: usize) -> Vec<Range<usize>> {
    let stack = if spans.iter().sum::<usize>() <= fit {
        1
    } else {
        STACK
    };
    (0..spans.len())
        .step_by(stack)
        .map(|start| start..(start + stack).min(spans.len()))
        .collect()
}

/// How many grid columns each of `columns` takes: its widest tile.
pub fn column_spans(spans: &[usize], columns: &[Range<usize>]) -> Vec<usize> {
    (columns.iter())
        .map(|column| spans[column.clone()].iter().copied().max().unwrap_or(0))
        .collect()
}

/// How wide the page shows the strip of `columns` (in grid columns each). The whole strip while it
/// fits in `fit` grid columns; otherwise the columns that fit whole, at least one, and `peek` of
/// the next, so a strip that scrolls says so.
pub fn view(columns: &[usize], fit: usize, peek: f32) -> f32 {
    let total: usize = columns.iter().sum();
    if total <= fit {
        return span_width(total);
    }
    let mut whole = 0;
    for (at, column) in columns.iter().enumerate() {
        if at > 0 && whole + column > fit {
            break;
        }
        whole += column;
    }
    span_width(whole) + GAP + peek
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
    }

    #[test]
    fn tiles_that_fit_side_by_side_take_a_column_each() {
        assert_eq!(columns(&[5, 3], 8), [0..1, 1..2]);
        assert_eq!(columns(&[3, 3], 8), [0..1, 1..2]);
        assert_eq!(columns(&[], 8), Vec::<Range<usize>>::new());
    }

    #[test]
    fn past_one_row_the_columns_stack_in_order() {
        assert_eq!(columns(&[3, 3, 4], 8), [0..2, 2..3]);
        assert_eq!(columns(&[3, 3, 4, 4, 5], 8), [0..2, 2..4, 4..5]);
        let spans = [3, 5, 4, 4, 3];
        let strip = columns(&spans, 8);
        assert_eq!(column_spans(&spans, &strip), [5, 4, 3], "each its widest");
    }

    #[test]
    fn the_view_shows_whole_columns_then_a_peek() {
        assert_eq!(view(&[5, 3], 8, 40.0), span_width(8), "it all fits");
        assert_eq!(view(&[4, 4, 3], 8, 40.0), span_width(8) + GAP + 40.0);
        assert_eq!(view(&[3, 4, 5], 8, 40.0), span_width(7) + GAP + 40.0);
        assert_eq!(
            view(&[9, 3], 8, 40.0),
            span_width(9) + GAP + 40.0,
            "a column wider than the page still shows whole"
        );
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
