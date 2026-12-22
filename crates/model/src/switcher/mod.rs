//! The window switcher's rules: which keys it takes from the app in front, which window is
//! chosen, and how the grid of live thumbnails is laid out and scrolled. Windows come most
//! recently used first, four to a row; with more than twelve, three rows show and the grid
//! scrolls to keep the chosen one in view.

mod keys;
mod layout;
mod motion;
mod pair;
mod recent;

pub use keys::{Heard, Key, Keys, Verdict};
pub use layout::{Sizes, fit};
pub use motion::Motion;
pub use pair::pair;
pub use recent::Recent;

use std::ops::Range;

/// Cards to a row.
pub const COLUMNS: usize = 4;
/// Rows in view; past `COLUMNS * ROWS` windows the grid scrolls.
pub const ROWS: usize = 3;

/// A step of the choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Tab: the next window, wrapping round.
    Next,
    /// Shift+Tab: the one before, wrapping round.
    Back,
    Left,
    Right,
    Up,
    Down,
}

/// The windows on show, which one is chosen, and the first row in view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    count: usize,
    chosen: usize,
    top: usize,
}

impl Grid {
    /// Opened by Tab: the window just left (the second most recent), or by Shift+Tab the
    /// least recent.
    pub fn open(count: usize, back: bool) -> Self {
        let chosen = match (count, back) {
            (0 | 1, _) => 0,
            (_, false) => 1,
            (_, true) => count - 1,
        };
        let mut grid = Self {
            count,
            chosen,
            top: 0,
        };
        grid.follow();
        grid
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.count
    }

    pub fn chosen(&self) -> Option<usize> {
        (self.count > 0).then_some(self.chosen)
    }

    /// The first row in view.
    pub fn top(&self) -> usize {
        self.top
    }

    pub fn columns(&self) -> usize {
        self.count.clamp(1, COLUMNS)
    }

    pub fn rows(&self) -> usize {
        self.count.div_ceil(COLUMNS).max(1)
    }

    pub fn rows_in_view(&self) -> usize {
        self.rows().min(ROWS)
    }

    /// The windows whose cards are in view.
    pub fn in_view(&self) -> Range<usize> {
        let start = self.top * COLUMNS;
        start..self.count.min(start + ROWS * COLUMNS)
    }

    /// Where window `at` sits in view: its column and its row counted from the top in view.
    pub fn slot(&self, at: usize) -> Option<(usize, usize)> {
        self.in_view()
            .contains(&at)
            .then(|| (at % COLUMNS, at / COLUMNS - self.top))
    }

    pub fn go(&mut self, step: Move) {
        if self.count == 0 {
            return;
        }
        let last = self.count - 1;
        let at = self.chosen;
        self.chosen = match step {
            Move::Next | Move::Right => (at + 1) % self.count,
            Move::Back | Move::Left => (at + last) % self.count,
            Move::Up => at.checked_sub(COLUMNS).unwrap_or(at),
            // Into a shorter last row, the last window.
            Move::Down if at / COLUMNS + 1 < self.rows() => (at + COLUMNS).min(last),
            Move::Down => at,
        };
        self.follow();
    }

    /// Choose window `at`, as the pointer does; one out of range is ignored.
    pub fn choose(&mut self, at: usize) {
        if at < self.count {
            self.chosen = at;
            self.follow();
        }
    }

    /// Scroll by `rows` (the wheel), leaving the choice where it is.
    pub fn scroll(&mut self, rows: isize) {
        let most = self.rows() - self.rows_in_view();
        self.top = self.top.saturating_add_signed(rows).min(most);
    }

    /// Window `at` went away: the rest close up behind it, and the choice stays on the window
    /// it was on, or the one that took its place.
    pub fn remove(&mut self, at: usize) {
        if at >= self.count {
            return;
        }
        self.count -= 1;
        if self.chosen > at || (self.chosen == self.count && self.chosen > 0) {
            self.chosen -= 1;
        }
        self.top = self.top.min(self.rows() - self.rows_in_view());
        self.follow();
    }

    /// Bring the chosen window's row into view.
    fn follow(&mut self) {
        let row = self.chosen / COLUMNS;
        if row < self.top {
            self.top = row;
        } else if row >= self.top + ROWS {
            self.top = row + 1 - ROWS;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_on_the_window_just_left() {
        assert_eq!(Grid::open(5, false).chosen(), Some(1));
        assert_eq!(Grid::open(5, true).chosen(), Some(4));
        assert_eq!(Grid::open(1, false).chosen(), Some(0));
        assert_eq!(Grid::open(0, false).chosen(), None);
    }

    #[test]
    fn tab_wraps_round() {
        let mut grid = Grid::open(3, false);
        grid.go(Move::Next);
        assert_eq!(grid.chosen(), Some(2));
        grid.go(Move::Next);
        assert_eq!(grid.chosen(), Some(0));
        grid.go(Move::Back);
        assert_eq!(grid.chosen(), Some(2));
    }

    #[test]
    fn arrows_move_on_the_grid() {
        // Ten windows: rows of 4, 4 and 2.
        let mut grid = Grid::open(10, false);
        grid.go(Move::Down);
        assert_eq!(grid.chosen(), Some(5));
        grid.go(Move::Down);
        // The last row is short: the last window.
        assert_eq!(grid.chosen(), Some(9));
        grid.go(Move::Down);
        assert_eq!(grid.chosen(), Some(9));
        grid.go(Move::Up);
        assert_eq!(grid.chosen(), Some(5));
        grid.go(Move::Up);
        grid.go(Move::Up);
        assert_eq!(grid.chosen(), Some(1));
    }

    #[test]
    fn four_to_a_row_and_three_rows_in_view() {
        let grid = Grid::open(6, false);
        assert_eq!(
            (grid.columns(), grid.rows(), grid.rows_in_view()),
            (4, 2, 2)
        );
        let grid = Grid::open(12, false);
        assert_eq!((grid.rows(), grid.rows_in_view()), (3, 3));
        assert_eq!(grid.in_view(), 0..12);
        let grid = Grid::open(18, false);
        assert_eq!((grid.rows(), grid.rows_in_view()), (5, 3));
        assert_eq!(grid.in_view(), 0..12);
        assert_eq!(Grid::open(2, false).columns(), 2);
    }

    #[test]
    fn the_grid_scrolls_to_follow_the_choice() {
        let mut grid = Grid::open(18, false);
        for _ in 0..11 {
            grid.go(Move::Next);
        }
        assert_eq!((grid.chosen(), grid.top()), (Some(12), 1));
        assert_eq!(grid.in_view(), 4..16);
        assert_eq!(grid.slot(12), Some((0, 2)));
        assert_eq!(grid.slot(2), None);
        // Shift+Tab from the start lands on the last window, scrolled to the bottom.
        let grid = Grid::open(18, true);
        assert_eq!((grid.chosen(), grid.top()), (Some(17), 2));
        assert_eq!(grid.in_view(), 8..18);
        // Wrapping back to the first scrolls up again.
        let mut grid = grid;
        grid.go(Move::Next);
        assert_eq!((grid.chosen(), grid.top()), (Some(0), 0));
    }

    #[test]
    fn the_wheel_scrolls_without_choosing() {
        let mut grid = Grid::open(18, false);
        grid.scroll(1);
        assert_eq!((grid.chosen(), grid.top()), (Some(1), 1));
        grid.scroll(5);
        assert_eq!(grid.top(), 2);
        grid.scroll(-9);
        assert_eq!(grid.top(), 0);
        let mut few = Grid::open(5, false);
        few.scroll(1);
        assert_eq!(few.top(), 0);
    }

    #[test]
    fn a_closed_window_leaves_the_choice_in_place() {
        let mut grid = Grid::open(5, false);
        grid.go(Move::Next);
        grid.remove(0);
        // Still on the same window, now one place earlier.
        assert_eq!((grid.count(), grid.chosen()), (4, Some(1)));
        // Closing the chosen one moves to the window that took its place.
        grid.remove(1);
        assert_eq!((grid.count(), grid.chosen()), (3, Some(1)));
        // The chosen last one closing moves back.
        grid.choose(2);
        grid.remove(2);
        assert_eq!(grid.chosen(), Some(1));
        grid.remove(0);
        grid.remove(0);
        assert_eq!(grid.chosen(), None);
    }

    #[test]
    fn removing_scrolls_back_when_rows_go() {
        let mut grid = Grid::open(13, true);
        assert_eq!(grid.top(), 1);
        grid.remove(12);
        assert_eq!((grid.top(), grid.chosen()), (0, Some(11)));
    }
}
