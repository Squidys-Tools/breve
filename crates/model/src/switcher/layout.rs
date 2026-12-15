//! The panel's geometry in physical pixels: its size for a grid, each card's box, a thumbnail
//! fitted in its box, and the tint laid around the boxes.

use crate::float::Rect;

/// The panel's measures in physical pixels at one scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    /// A card's thumbnail box.
    pub card: (i32, i32),
    /// Between cards across, and between a card's title and the next row.
    pub gap: (i32, i32),
    /// Around the grid, and the room under each thumbnail for its title.
    pub pad: i32,
    pub label: i32,
    /// The panel's corners, no larger than `pad` so the corners stay clear of the cards.
    pub radius: i32,
}

/// The cards' size at 100%, logical pixels; a screen too small for it gets smaller cards.
const CARD: (f32, f32) = (224.0, 140.0);
const GAP: (f32, f32) = (18.0, 6.0);
const PAD: f32 = 20.0;
const LABEL: f32 = 36.0;
/// The share of the work area the panel may cover at most.
const MOST: f32 = 0.9;

impl Sizes {
    /// The measures at `scale` for a grid of `columns` by `rows`, shrunk to fit `work` (the
    /// work area's size, physical pixels).
    pub fn new(scale: f32, columns: usize, rows: usize, work: (i32, i32)) -> Self {
        let at = |factor: f32| {
            let px = |v: f32| (v * scale * factor).round() as i32;
            Self {
                card: (px(CARD.0), px(CARD.1)),
                gap: (px(GAP.0), px(GAP.1)),
                pad: px(PAD),
                label: px(LABEL),
                radius: px(PAD),
            }
        };
        let whole = at(1.0);
        let (width, height) = whole.panel(columns, rows);
        let room = |have: i32, need: i32| have as f32 * MOST / need.max(1) as f32;
        let factor = room(work.0, width).min(room(work.1, height)).min(1.0);
        if factor < 1.0 { at(factor) } else { whole }
    }

    /// The panel for a grid of `columns` by `rows` in view.
    pub fn panel(&self, columns: usize, rows: usize) -> (i32, i32) {
        let (columns, rows) = (columns.max(1) as i32, rows.max(1) as i32);
        (
            2 * self.pad + columns * self.card.0 + (columns - 1) * self.gap.0,
            2 * self.pad + rows * (self.card.1 + self.label) + (rows - 1) * self.gap.1,
        )
    }

    /// The thumbnail box at `column` and `row` in view, from the panel's top left.
    pub fn cell(&self, column: usize, row: usize) -> Rect {
        let left = self.pad + column as i32 * (self.card.0 + self.gap.0);
        let top = self.pad + row as i32 * (self.card.1 + self.label + self.gap.1);
        Rect {
            left,
            top,
            right: left + self.card.0,
            bottom: top + self.card.1,
        }
    }
}

/// A window of `source` size drawn as large as fits in `cell`, centred; at most at its own size.
pub fn fit(source: (i32, i32), cell: Rect) -> Rect {
    let (width, height) = (cell.right - cell.left, cell.bottom - cell.top);
    if source.0 <= 0 || source.1 <= 0 {
        return cell;
    }
    let scale = (width as f32 / source.0 as f32)
        .min(height as f32 / source.1 as f32)
        .min(1.0);
    let (w, h) = (
        (source.0 as f32 * scale).round() as i32,
        (source.1 as f32 * scale).round() as i32,
    );
    let left = cell.left + (width - w) / 2;
    let top = cell.top + (height - h) / 2;
    Rect {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

/// The panel's tint as rectangles covering a panel of `size` except `holes`, where the
/// thumbnails go: DWM may draw them under the window's own drawing, so nothing is drawn there.
/// Each band between the holes' tops and bottoms is cut around the holes it crosses.
pub fn fill(size: (i32, i32), holes: &[Rect]) -> Vec<Rect> {
    let mut edges: Vec<i32> = vec![0, size.1];
    for hole in holes {
        edges.extend([hole.top.clamp(0, size.1), hole.bottom.clamp(0, size.1)]);
    }
    edges.sort_unstable();
    edges.dedup();
    let mut pieces = Vec::new();
    for band in edges.windows(2) {
        let (top, bottom) = (band[0], band[1]);
        let mut across: Vec<(i32, i32)> = (holes.iter())
            .filter(|hole| hole.top <= top && hole.bottom >= bottom)
            .map(|hole| (hole.left, hole.right))
            .collect();
        across.sort_unstable();
        let mut left = 0;
        for (start, end) in across.into_iter().chain([(size.0, size.0)]) {
            if start > left {
                pieces.push(Rect {
                    left,
                    top,
                    right: start,
                    bottom,
                });
            }
            left = left.max(end);
        }
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_fits_its_grid() {
        let sizes = Sizes::new(1.0, 4, 3, (1920, 1040));
        assert_eq!(sizes.card, (224, 140));
        let (width, height) = sizes.panel(4, 3);
        assert_eq!(width, 2 * 20 + 4 * 224 + 3 * 18);
        assert_eq!(height, 2 * 20 + 3 * (140 + 36) + 2 * 6);
        let cell = sizes.cell(1, 2);
        assert_eq!(
            (cell.left, cell.top),
            (20 + 224 + 18, 20 + 2 * (140 + 36 + 6))
        );
        // At 150% everything is half as large again.
        assert_eq!(Sizes::new(1.5, 4, 3, (2880, 1560)).card, (336, 210));
    }

    #[test]
    fn a_small_screen_gets_smaller_cards() {
        let sizes = Sizes::new(1.0, 4, 3, (1024, 560));
        let (width, height) = sizes.panel(4, 3);
        assert!(width <= 1024 && height as f32 <= 560.0 * MOST + 1.0);
        assert!(sizes.card.0 < 224);
    }

    #[test]
    fn a_thumbnail_keeps_its_shape() {
        let cell = Rect {
            left: 0,
            top: 0,
            right: 224,
            bottom: 140,
        };
        // A tall window: full height, centred across.
        let tall = fit((800, 1000), cell);
        assert_eq!((tall.bottom - tall.top, tall.right - tall.left), (140, 112));
        assert_eq!(tall.left, 56);
        // A wide one: full width.
        let wide = fit((1920, 600), cell);
        assert_eq!(wide.right - wide.left, 224);
        // A tiny one isn't blown up.
        let tiny = fit((100, 50), cell);
        assert_eq!((tiny.right - tiny.left, tiny.bottom - tiny.top), (100, 50));
    }

    #[test]
    fn the_tint_leaves_the_thumbnails_clear() {
        let sizes = Sizes::new(1.0, 2, 1, (1920, 1040));
        let size = sizes.panel(2, 1);
        let holes = [sizes.cell(0, 0), sizes.cell(1, 0)];
        let pieces = fill(size, &holes);
        // Above the cards, three pieces across them, and below: five.
        assert_eq!(pieces.len(), 5);
        let area = |r: &Rect| (r.right - r.left) * (r.bottom - r.top);
        let covered: i32 = pieces.iter().map(area).sum();
        assert_eq!(
            covered,
            size.0 * size.1 - holes.iter().map(area).sum::<i32>()
        );
        for piece in &pieces {
            for hole in &holes {
                let overlaps = piece.left < hole.right
                    && hole.left < piece.right
                    && piece.top < hole.bottom
                    && hole.top < piece.bottom;
                assert!(!overlaps, "{piece:?} covers {hole:?}");
            }
        }
        // The top and bottom pieces span the panel, so they take its round corners.
        assert_eq!(
            (pieces[0].left, pieces[0].right, pieces[0].top),
            (0, size.0, 0)
        );
        let last = pieces[pieces.len() - 1];
        assert_eq!((last.left, last.right, last.bottom), (0, size.0, size.1));
    }
}
