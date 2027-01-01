//! What the palettes share: stepping through a list by keys, and the card of actions over one.

/// How many rows Page Up and Page Down turn by.
const PAGE: isize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

impl Step {
    /// The row it comes to from row `at` of `count`.
    pub(crate) fn from(self, at: usize, count: usize) -> usize {
        let to = match self {
            Step::Up => at.saturating_sub(1),
            Step::Down => at + 1,
            Step::PageUp => at.saturating_add_signed(-PAGE),
            Step::PageDown => at.saturating_add_signed(PAGE),
            Step::First => 0,
            Step::Last => usize::MAX,
        };
        to.min(count.saturating_sub(1))
    }
}

/// The card of what can be done with the row a list is on.
#[derive(Default)]
pub struct Panel {
    pub search: String,
    pub lit: usize,
}

impl Panel {
    pub(crate) fn type_in(&mut self, typed: String) {
        self.search = typed;
        self.lit = 0;
    }
}

/// How far a list `tall` rows high, scrolled to `offset`, scrolls for what is at `top` to show.
pub(crate) fn in_view(offset: f32, tall: f32, top: f32, height: f32) -> f32 {
    top.min(offset).max(top + height - tall)
}
