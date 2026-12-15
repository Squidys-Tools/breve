//! The emoji picker's grid: each section's emoji in rows of `columns` under its heading, where
//! each row and heading sits, and where the arrows take the selection. Cells are counted across
//! the sections in order, so a cell is one number from the first emoji to the last.

/// A way the arrows, Home, End and the page keys move the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    /// `n` rows up or down, as the page keys do.
    PageUp(usize),
    PageDown(usize),
    Home,
    End,
}

/// A heading or a row of cells, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Header {
        block: usize,
    },
    /// Cells `first` up to `end` of the whole grid.
    Row {
        first: usize,
        end: usize,
    },
}

pub struct Grid {
    columns: usize,
    /// Each section's first cell, and the number of cells after the last.
    starts: Vec<usize>,
}

impl Grid {
    /// Sections of `lengths` cells, in rows of `columns`. An empty section has no heading.
    pub fn new(columns: usize, lengths: impl IntoIterator<Item = usize>) -> Grid {
        let mut starts = vec![0];
        for length in lengths {
            if length > 0 {
                starts.push(starts.last().copied().unwrap_or(0) + length);
            }
        }
        Grid {
            columns: columns.max(1),
            starts,
        }
    }

    pub fn len(&self) -> usize {
        self.starts.last().copied().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn blocks(&self) -> usize {
        self.starts.len() - 1
    }

    fn block_of(&self, at: usize) -> usize {
        self.starts.partition_point(|start| *start <= at) - 1
    }

    /// The section cell `at` is in, and its row and column there.
    fn place(&self, at: usize) -> (usize, usize, usize) {
        let block = self.block_of(at);
        let offset = at - self.starts[block];
        (block, offset / self.columns, offset % self.columns)
    }

    fn block_rows(&self, block: usize) -> usize {
        (self.starts[block + 1] - self.starts[block]).div_ceil(self.columns)
    }

    /// The cell at `row` and `column` of section `block`, or its last cell if that row is short.
    fn cell(&self, block: usize, row: usize, column: usize) -> usize {
        (self.starts[block] + row * self.columns + column).min(self.starts[block + 1] - 1)
    }

    /// Where `step` takes the selection from cell `at`. It stays put at the ends.
    pub fn moved(&self, at: usize, step: Move) -> usize {
        if self.is_empty() {
            return 0;
        }
        let last = self.len() - 1;
        let at = at.min(last);
        match step {
            Move::Left => at.saturating_sub(1),
            Move::Right => (at + 1).min(last),
            Move::Home => 0,
            Move::End => last,
            Move::Up => self.up(at),
            Move::Down => self.down(at),
            Move::PageUp(rows) => (0..rows).fold(at, |at, _| self.up(at)),
            Move::PageDown(rows) => (0..rows).fold(at, |at, _| self.down(at)),
        }
    }

    /// The row above in the same column, across a heading into the section before.
    fn up(&self, at: usize) -> usize {
        match self.place(at) {
            (0, 0, _) => at,
            (block, 0, column) => {
                let before = block - 1;
                self.cell(before, self.block_rows(before) - 1, column)
            }
            (block, row, column) => self.cell(block, row - 1, column),
        }
    }

    /// The row below in the same column, or the last cell of a shorter one, across a heading.
    fn down(&self, at: usize) -> usize {
        let (block, row, column) = self.place(at);
        if row + 1 < self.block_rows(block) {
            self.cell(block, row + 1, column)
        } else if block + 1 < self.blocks() {
            self.cell(block + 1, 0, column)
        } else {
            at
        }
    }

    /// Every heading and row, top to bottom, each with its top: headings `header` tall, rows `row`.
    pub fn lines(&self, header: f32, row: f32) -> Vec<(Line, f32)> {
        let mut lines = Vec::new();
        let mut top = 0.0;
        for block in 0..self.blocks() {
            lines.push((Line::Header { block }, top));
            top += header;
            let end = self.starts[block + 1];
            for first in (self.starts[block]..end).step_by(self.columns) {
                lines.push((
                    Line::Row {
                        first,
                        end: (first + self.columns).min(end),
                    },
                    top,
                ));
                top += row;
            }
        }
        lines
    }

    /// The top of the row cell `at` is in, laid out as [`Grid::lines`] does.
    pub fn top(&self, at: usize, header: f32, row: f32) -> f32 {
        if self.is_empty() {
            return 0.0;
        }
        let (block, in_block, _) = self.place(at.min(self.len() - 1));
        let rows_before: usize = (0..block).map(|before| self.block_rows(before)).sum();
        (block + 1) as f32 * header + (rows_before + in_block) as f32 * row
    }

    /// The whole grid's height.
    pub fn height(&self, header: f32, row: f32) -> f32 {
        let rows: usize = (0..self.blocks()).map(|block| self.block_rows(block)).sum();
        self.blocks() as f32 * header + rows as f32 * row
    }

    /// The column cell `at` is in.
    pub fn column(&self, at: usize) -> usize {
        self.place(at.min(self.len().saturating_sub(1))).2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two sections in rows of 4: cells 0..6 (a full row and a row of 2), then 6..9.
    fn grid() -> Grid {
        Grid::new(4, [6, 0, 3])
    }

    #[test]
    fn left_and_right_run_on_across_rows_and_sections_and_stop_at_the_ends() {
        let grid = grid();
        assert_eq!(grid.moved(0, Move::Left), 0);
        assert_eq!(grid.moved(3, Move::Right), 4);
        assert_eq!(grid.moved(5, Move::Right), 6);
        assert_eq!(grid.moved(6, Move::Left), 5);
        assert_eq!(grid.moved(8, Move::Right), 8);
    }

    #[test]
    fn down_keeps_the_column_and_a_short_row_takes_its_last_cell() {
        let grid = grid();
        assert_eq!(grid.moved(1, Move::Down), 5);
        assert_eq!(grid.moved(3, Move::Down), 5);
        // The section's last row goes to the next section's first, same column.
        assert_eq!(grid.moved(5, Move::Down), 7);
        assert_eq!(grid.moved(4, Move::Down), 6);
        assert_eq!(grid.moved(7, Move::Down), 7);
    }

    #[test]
    fn up_crosses_a_heading_into_the_last_row_before_it() {
        let grid = grid();
        assert_eq!(grid.moved(5, Move::Up), 1);
        assert_eq!(grid.moved(6, Move::Up), 4);
        assert_eq!(grid.moved(8, Move::Up), 5);
        assert_eq!(grid.moved(2, Move::Up), 2);
    }

    #[test]
    fn pages_home_and_end() {
        let grid = grid();
        assert_eq!(grid.moved(0, Move::PageDown(2)), 6);
        assert_eq!(grid.moved(7, Move::PageUp(9)), 1);
        assert_eq!(grid.moved(4, Move::Home), 0);
        assert_eq!(grid.moved(0, Move::End), 8);
        assert_eq!(Grid::new(4, []).moved(3, Move::Down), 0);
    }

    #[test]
    fn lines_and_tops_agree() {
        let grid = grid();
        let lines = grid.lines(20.0, 50.0);
        assert_eq!(
            lines,
            [
                (Line::Header { block: 0 }, 0.0),
                (Line::Row { first: 0, end: 4 }, 20.0),
                (Line::Row { first: 4, end: 6 }, 70.0),
                (Line::Header { block: 1 }, 120.0),
                (Line::Row { first: 6, end: 9 }, 140.0),
            ]
        );
        assert_eq!(grid.top(5, 20.0, 50.0), 70.0);
        assert_eq!(grid.top(8, 20.0, 50.0), 140.0);
        assert_eq!(grid.height(20.0, 50.0), 190.0);
        assert_eq!(grid.column(5), 1);
    }
}
