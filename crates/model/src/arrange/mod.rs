//! Arranging windows, after Loop on the Mac: hold a key, and a ring opens at the pointer. A move
//! of the pointer toward a side, or an arrow key, picks a place for the window in front; the same
//! again steps through that side's sizes; letting go puts the window there. The places and their
//! sizes are here, the keys in [`keys`], the pointer on the ring in [`ring`], and what is chosen
//! while the key is held in [`session`]. Physical screen pixels throughout.

mod edges;
mod keys;
pub mod kwin;
mod past;
mod ring;
mod session;

pub use edges::Edges;
pub use keys::{HOLD, Heard, Key, Keys, Side, Trigger, Verdict};
pub use past::Past;
pub use ring::{Aim, aim, middle, turned_to};
pub use session::{Placement, Screen, Session, Window};

use crate::float::Rect;

/// A place on a screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Full,
    /// Most of the screen, its edges showing all round.
    AlmostFull,
    /// The middle of the screen, at the window's own size.
    Centre,
    MiddleThird,
    LeftHalf,
    LeftThird,
    LeftTwoThirds,
    RightHalf,
    RightThird,
    RightTwoThirds,
    TopHalf,
    TopThird,
    TopTwoThirds,
    BottomHalf,
    BottomThird,
    BottomTwoThirds,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// A place's sides as shares of the screen: left, top, right, bottom.
type Share = (f32, f32, f32, f32);

const THIRD: f32 = 1.0 / 3.0;
const TWO_THIRDS: f32 = 2.0 / 3.0;
/// What [`Spot::AlmostFull`] leaves free on each side.
const ALMOST: f32 = 0.05;

impl Spot {
    /// None for [`Spot::Centre`], whose size is the window's.
    pub fn share(self) -> Option<Share> {
        Some(match self {
            Spot::Full => (0.0, 0.0, 1.0, 1.0),
            Spot::AlmostFull => (ALMOST, ALMOST, 1.0 - ALMOST, 1.0 - ALMOST),
            Spot::Centre => return None,
            Spot::MiddleThird => (THIRD, 0.0, TWO_THIRDS, 1.0),
            Spot::LeftHalf => (0.0, 0.0, 0.5, 1.0),
            Spot::LeftThird => (0.0, 0.0, THIRD, 1.0),
            Spot::LeftTwoThirds => (0.0, 0.0, TWO_THIRDS, 1.0),
            Spot::RightHalf => (0.5, 0.0, 1.0, 1.0),
            Spot::RightThird => (TWO_THIRDS, 0.0, 1.0, 1.0),
            Spot::RightTwoThirds => (THIRD, 0.0, 1.0, 1.0),
            Spot::TopHalf => (0.0, 0.0, 1.0, 0.5),
            Spot::TopThird => (0.0, 0.0, 1.0, THIRD),
            Spot::TopTwoThirds => (0.0, 0.0, 1.0, TWO_THIRDS),
            Spot::BottomHalf => (0.0, 0.5, 1.0, 1.0),
            Spot::BottomThird => (0.0, TWO_THIRDS, 1.0, 1.0),
            Spot::BottomTwoThirds => (0.0, THIRD, 1.0, 1.0),
            Spot::TopLeft => (0.0, 0.0, 0.5, 0.5),
            Spot::TopRight => (0.5, 0.0, 1.0, 0.5),
            Spot::BottomLeft => (0.0, 0.5, 0.5, 1.0),
            Spot::BottomRight => (0.5, 0.5, 1.0, 1.0),
        })
    }

    /// The place on a screen's `work` area for a window of `size`, `gap` from the screen's edges
    /// and from a neighbour in the place beside it.
    pub fn frame(self, work: Rect, size: (i32, i32), gap: i32) -> Rect {
        let Some((left, top, right, bottom)) = self.share() else {
            return centred(size, inset(work, gap));
        };
        // Two windows side by side each give half the gap between them.
        let edge = |share: f32, start: i32, end: i32, inward: i32| {
            let at = start + ((end - start) as f32 * share).round() as i32;
            let outer = share <= 0.0 || share >= 1.0;
            at + inward * if outer { gap } else { gap / 2 }
        };
        Rect {
            left: edge(left, work.left, work.right, 1),
            top: edge(top, work.top, work.bottom, 1),
            right: edge(right, work.left, work.right, -1),
            bottom: edge(bottom, work.top, work.bottom, -1),
        }
    }
}

/// What one side of the ring, or one key, picks: the same place in a few sizes, stepped through
/// by picking it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    TopLeft,
    Fill,
    Centre,
}

impl Slot {
    /// Those round the ring, clockwise from the top.
    pub const ROUND: [Slot; 8] = [
        Slot::Top,
        Slot::TopRight,
        Slot::Right,
        Slot::BottomRight,
        Slot::Bottom,
        Slot::BottomLeft,
        Slot::Left,
        Slot::TopLeft,
    ];

    pub fn spots(self) -> &'static [Spot] {
        match self {
            Slot::Top => &[Spot::TopHalf, Spot::TopThird, Spot::TopTwoThirds],
            Slot::TopRight => &[Spot::TopRight],
            Slot::Right => &[Spot::RightHalf, Spot::RightThird, Spot::RightTwoThirds],
            Slot::BottomRight => &[Spot::BottomRight],
            Slot::Bottom => &[Spot::BottomHalf, Spot::BottomThird, Spot::BottomTwoThirds],
            Slot::BottomLeft => &[Spot::BottomLeft],
            Slot::Left => &[Spot::LeftHalf, Spot::LeftThird, Spot::LeftTwoThirds],
            Slot::TopLeft => &[Spot::TopLeft],
            Slot::Fill => &[Spot::Full, Spot::AlmostFull],
            Slot::Centre => &[Spot::Centre, Spot::MiddleThird],
        }
    }

    /// Which side of the ring it is, as [`Slot::ROUND`] orders them.
    pub fn sector(self) -> Option<usize> {
        Slot::ROUND.iter().position(|slot| *slot == self)
    }
}

/// A frame of `size`, shrunk to fit `area`, in its middle.
fn centred(size: (i32, i32), area: Rect) -> Rect {
    let (wide, tall) = (area.right - area.left, area.bottom - area.top);
    let (width, height) = (size.0.min(wide), size.1.min(tall));
    let (left, top) = (
        area.left + (wide - width) / 2,
        area.top + (tall - height) / 2,
    );
    Rect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

fn inset(area: Rect, by: i32) -> Rect {
    Rect {
        left: area.left + by,
        top: area.top + by,
        right: area.right - by,
        bottom: area.bottom - by,
    }
}

/// The middle of `area`: no desktop on Linux tells where a maximized window goes when it is restored.
pub fn inner(area: Rect) -> Rect {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    Rect {
        left: area.left + width / 6,
        top: area.top + height / 6,
        right: area.right - width / 6,
        bottom: area.bottom - height / 6,
    }
}

fn size(frame: Rect) -> (i32, i32) {
    (frame.right - frame.left, frame.bottom - frame.top)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect {
        left: 100,
        top: 0,
        right: 2020,
        bottom: 1040,
    };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn neighbours_meet_exactly_without_a_gap() {
        let at = |spot: Spot| spot.frame(WORK, (0, 0), 0);
        assert_eq!(at(Spot::LeftHalf), rect(100, 0, 1060, 1040));
        assert_eq!(at(Spot::RightHalf), rect(1060, 0, 2020, 1040));
        for (left, right) in [
            (Spot::LeftThird, Spot::RightTwoThirds),
            (Spot::LeftTwoThirds, Spot::RightThird),
            (Spot::LeftThird, Spot::MiddleThird),
            (Spot::BottomLeft, Spot::BottomRight),
        ] {
            assert_eq!(at(left).right, at(right).left, "{left:?} beside {right:?}");
        }
    }

    #[test]
    fn a_gap_is_as_wide_between_windows_as_at_the_edges() {
        let at = |spot: Spot| spot.frame(WORK, (0, 0), 16);
        let (left, right) = (at(Spot::TopLeft), at(Spot::BottomRight));
        assert_eq!((left.left, left.top), (116, 16));
        assert_eq!((right.right, right.bottom), (2004, 1024));
        assert_eq!(right.left - left.right, 16);
        assert_eq!(right.top - left.bottom, 16);
        assert_eq!(at(Spot::Full), rect(116, 16, 2004, 1024));
    }

    #[test]
    fn centring_keeps_the_size_unless_it_is_too_big() {
        let small = Spot::Centre.frame(WORK, (800, 600), 0);
        assert_eq!(small, rect(660, 220, 1460, 820));
        let big = Spot::Centre.frame(WORK, (4000, 600), 10);
        assert_eq!(big, rect(110, 220, 2010, 820));
    }
}
