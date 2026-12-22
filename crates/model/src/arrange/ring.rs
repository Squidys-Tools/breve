//! The pointer on the ring: how far it has gone from where the ring opened, and toward which side.

use std::f32::consts::TAU;

/// Nearer than this to where the ring opened, the pointer picks nothing. Logical pixels.
const STILL: f32 = 10.0;
/// Farther than this it points at a side; between the two it fills the screen.
const SIDES: f32 = 30.0;

/// What the pointer points at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aim {
    #[default]
    Nothing,
    Fill,
    /// A side, clockwise from the top as `Slot::ROUND` orders them.
    Side(usize),
}

/// What an `offset` (logical pixels) from where the ring opened points at.
pub fn aim(offset: (f32, f32)) -> Aim {
    let (x, y) = offset;
    let away = x.hypot(y);
    if away < STILL {
        return Aim::Nothing;
    }
    if away < SIDES {
        return Aim::Fill;
    }
    let sector = (x.atan2(-y).rem_euclid(TAU) / (TAU / 8.0)).round() as usize % 8;
    Aim::Side(sector)
}

/// The middle of side `sector`, radians clockwise from the top.
pub fn middle(sector: usize) -> f32 {
    sector as f32 * TAU / 8.0
}

/// The angle a light standing at `from` turns to for `to`: the same direction, the short way
/// round.
pub fn turned_to(from: f32, to: f32) -> f32 {
    from + (to - from + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::Slot;

    #[test]
    fn each_direction_points_at_its_side() {
        for (offset, slot) in [
            ((0.0, -80.0), Slot::Top),
            ((60.0, -60.0), Slot::TopRight),
            ((80.0, 5.0), Slot::Right),
            ((60.0, 50.0), Slot::BottomRight),
            ((0.0, 500.0), Slot::Bottom),
            ((-60.0, 60.0), Slot::BottomLeft),
            ((-80.0, 0.0), Slot::Left),
            ((-60.0, -60.0), Slot::TopLeft),
            // Just left of straight up is still up.
            ((-5.0, -80.0), Slot::Top),
        ] {
            assert_eq!(
                slot.sector().map(Aim::Side),
                Some(aim(offset)),
                "{offset:?}"
            );
        }
    }

    #[test]
    fn a_nudge_fills_and_a_still_pointer_picks_nothing() {
        assert_eq!(aim((0.0, 0.0)), Aim::Nothing);
        assert_eq!(aim((4.0, -5.0)), Aim::Nothing);
        assert_eq!(aim((0.0, 20.0)), Aim::Fill);
    }

    #[test]
    fn the_light_turns_the_short_way() {
        let (top, top_left, left) = (middle(0), middle(7), middle(6));
        let turned = turned_to(top, top_left);
        assert!((turned + TAU / 8.0).abs() < 1e-4, "{turned}");
        let on = turned_to(turned, left);
        assert!((on + TAU / 4.0).abs() < 1e-4, "{on}");
        assert!((turned_to(on, top)).abs() < 1e-4);
    }
}
