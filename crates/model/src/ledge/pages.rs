//! The ledge's pages: the row holds as many chips as fit side by side, and the rest wait on pages after
//! it. Every page but the last is full and starts where the one before ends, so a file that lands or
//! leaves moves none of the chips before it.

/// The chips on one page.
pub const PAGE: usize = 4;

/// How many pages `count` chips take.
pub fn pages(count: usize) -> usize {
    count.div_ceil(PAGE)
}

/// The page chip `index` is on.
pub fn page_of(index: usize) -> usize {
    index / PAGE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_chips_to_a_page() {
        assert_eq!([0, 1, 4, 5, 8, 20].map(pages), [0, 1, 1, 2, 2, 5]);
        assert_eq!([0, 3, 4, 19].map(page_of), [0, 0, 1, 4]);
    }
}
