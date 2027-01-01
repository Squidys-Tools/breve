//! Many small pictures on a few textures, so that a whole notch of words draws at once.

/// The side of a page, and what a shelf's height is rounded up to.
pub const SIDE: u32 = 1024;
const STEP: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub page: usize,
    pub x: u32,
    pub y: u32,
    width: u32,
}

struct Shelf {
    y: u32,
    height: u32,
    /// The gaps left on it, from the left: where each starts, and how wide it is.
    gaps: Vec<(u32, u32)>,
}

#[derive(Default)]
struct Page {
    shelves: Vec<Shelf>,
    side: u32,
    taken: usize,
}

/// Where everything is on the pages. Their pixels are kept by whoever asks.
#[derive(Default)]
pub struct Atlas {
    pages: Vec<Page>,
}

impl Page {
    fn new(side: u32) -> Self {
        Self {
            side,
            ..Self::default()
        }
    }

    fn take(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        let fits = |shelf: &&mut Shelf| {
            shelf.height >= height
                && shelf.height <= height + height / 2
                && shelf.gaps.iter().any(|gap| gap.1 >= width)
        };
        if let Some(shelf) = self
            .shelves
            .iter_mut()
            .filter(fits)
            .min_by_key(|shelf| shelf.height)
            && let Some(gap) = shelf.gaps.iter_mut().find(|gap| gap.1 >= width)
        {
            let x = gap.0;
            *gap = (gap.0 + width, gap.1 - width);
            self.taken += 1;
            return Some((x, shelf.y));
        }
        let y = self
            .shelves
            .last()
            .map_or(0, |shelf| shelf.y + shelf.height);
        if y + height > self.side || width > self.side {
            return None;
        }
        self.shelves.push(Shelf {
            y,
            height,
            gaps: vec![(width, self.side - width)],
        });
        self.taken += 1;
        Some((0, y))
    }
}

impl Atlas {
    /// A place of this size, and the side of the page it is on, which may be a new one.
    pub fn take(&mut self, width: u32, height: u32) -> (Place, u32) {
        let height = height.next_multiple_of(STEP);
        for (index, page) in self.pages.iter_mut().enumerate() {
            if let Some((x, y)) = page.take(width, height) {
                let place = Place {
                    page: index,
                    x,
                    y,
                    width,
                };
                return (place, page.side);
            }
        }
        let side = SIDE.max(width).max(height).next_power_of_two();
        let mut page = Page::new(side);
        let (x, y) = page.take(width, height).unwrap_or_default();
        self.pages.push(page);
        let place = Place {
            page: self.pages.len() - 1,
            x,
            y,
            width,
        };
        (place, side)
    }

    pub fn give_back(&mut self, place: Place) {
        let Some(page) = self.pages.get_mut(place.page) else {
            return;
        };
        page.taken = page.taken.saturating_sub(1);
        if page.taken == 0 {
            page.shelves.clear();
            return;
        }
        if let Some(shelf) = page.shelves.iter_mut().find(|shelf| shelf.y == place.y) {
            shelf.gaps.push((place.x, place.width));
            shelf.gaps.sort_unstable();
            shelf.gaps.dedup_by(|next, gap| {
                let meets = gap.0 + gap.1 == next.0;
                if meets {
                    gap.1 += next.1;
                }
                meets
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apart(a: (Place, u32), b: (Place, u32)) -> bool {
        let ((a, tall_a), (b, tall_b)) = (a, b);
        a.page != b.page
            || a.x + a.width <= b.x
            || b.x + b.width <= a.x
            || a.y + tall_a <= b.y
            || b.y + tall_b <= a.y
    }

    #[test]
    fn places_never_overlap_as_they_come_and_go() {
        let mut atlas = Atlas::default();
        let mut kept: Vec<(Place, u32)> = Vec::new();
        for turn in 0..4000_u32 {
            let size = (8 + turn * 37 % 290, 10 + turn * 13 % 40);
            let (place, side) = atlas.take(size.0, size.1);
            assert!(place.x + size.0 <= side && place.y + size.1 <= side);
            assert!(kept.iter().all(|other| apart(*other, (place, size.1))));
            kept.push((place, size.1));
            if kept.len() > 60 {
                let (gone, _) = kept.swap_remove((turn * 7 % 60) as usize);
                atlas.give_back(gone);
            }
        }
        assert_eq!(atlas.pages.len(), 1, "what is given back is used again");
    }

    #[test]
    fn something_larger_than_a_page_gets_a_page_of_its_own() {
        let mut atlas = Atlas::default();
        let (place, side) = atlas.take(1500, 30);
        assert_eq!((place.x, place.y, side), (0, 0, 2048));
    }
}
