//! Where each window was before it was arranged, to put it back.

use super::session::Window;
use crate::float::Rect;

/// How many windows are remembered; the longest untouched is forgotten first.
const MOST: usize = 64;
/// How far a window may have ended up from where it was put (an app rounds its size, a border is
/// drawn outside), physical pixels.
const SLACK: i32 = 24;

#[derive(Clone, Copy, Debug)]
struct Kept {
    id: usize,
    original: Rect,
    placed: Rect,
}

#[derive(Clone, Debug, Default)]
pub struct Past(Vec<Kept>);

impl Past {
    /// Where `window` was before it was arranged, if it is still where it was put.
    pub fn original(&self, window: &Window) -> Option<Rect> {
        self.kept(window).map(|kept| kept.original)
    }

    /// `window` is on its way to `placed`.
    pub fn arranged(&mut self, window: &Window, placed: Rect) {
        let original = self.original(window).unwrap_or(window.restored);
        self.0.retain(|kept| kept.id != window.id);
        if self.0.len() == MOST {
            self.0.remove(0);
        }
        self.0.push(Kept {
            id: window.id,
            original,
            placed,
        });
    }

    /// `window` was put back.
    pub fn forget(&mut self, window: &Window) {
        self.0.retain(|kept| kept.id != window.id);
    }

    /// Only the corner counts: an app with a least size ends up bigger than it was asked to be.
    fn kept(&self, window: &Window) -> Option<&Kept> {
        self.0.iter().find(|kept| {
            kept.id == window.id
                && (kept.placed.left - window.frame.left).abs() <= SLACK
                && (kept.placed.top - window.frame.top).abs() <= SLACK
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(left: i32, right: i32) -> Window {
        let frame = Rect {
            left,
            top: 0,
            right,
            bottom: 500,
        };
        Window {
            id: 7,
            frame,
            restored: frame,
            maximized: false,
            resizable: true,
        }
    }

    #[test]
    fn the_first_place_is_kept_through_several_moves() {
        let mut past = Past::default();
        let (first, second, third) = (window(100, 700), window(0, 960), window(960, 1920));
        assert_eq!(past.original(&first), None);
        past.arranged(&first, second.frame);
        past.arranged(&second, third.frame);
        assert_eq!(past.original(&third), Some(first.frame));
        past.forget(&third);
        assert_eq!(past.original(&third), None);
    }

    #[test]
    fn a_window_moved_by_hand_starts_again() {
        let mut past = Past::default();
        past.arranged(&window(100, 700), window(0, 960).frame);
        let dragged = window(300, 1260);
        assert_eq!(past.original(&dragged), None);
        past.arranged(&dragged, window(0, 960).frame);
        assert_eq!(past.original(&window(0, 960)), Some(dragged.frame));
    }

    #[test]
    fn a_window_that_would_not_shrink_is_still_the_one_arranged() {
        let mut past = Past::default();
        past.arranged(&window(100, 900), window(0, 640).frame);
        assert_eq!(past.original(&window(0, 800)), Some(window(100, 900).frame));
    }
}
