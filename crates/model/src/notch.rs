//! The notch's outline: a body hanging from the top edge of the screen, square at the top and
//! rounded at the bottom, with a small concave flare ("ear") either side where it meets the
//! edge, as on a MacBook. Pure geometry in logical pixels; no OS calls.

/// How far each ear reaches out from the body, at most (the open notch).
pub const EAR: f32 = 16.0;
/// Droppy's ears reach out about this share of the notch's height.
const EAR_SHARE: f32 = 0.14;
/// But never smaller than this, so the closed notch still flares into the edge.
const MIN_EAR: f32 = 6.0;
/// The bottom corners never round more than this (the open notch).
pub const MAX_RADIUS: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notch {
    pub body_width: f32,
    pub height: f32,
    /// Room left for an ear on each side of the body; zero when the glass can't draw them.
    pub ear_slot: f32,
    /// The ear's current size: it shrinks with a short notch so it never outgrows the body.
    pub ear: f32,
    /// Radius of the bottom corners.
    pub radius: f32,
}

impl Notch {
    pub fn new(body_width: f32, height: f32, ears: bool) -> Self {
        let height = height.max(0.0);
        let ear_slot = if ears { EAR } else { 0.0 };
        Self {
            body_width,
            height,
            ear_slot,
            ear: (height * EAR_SHARE)
                .max(MIN_EAR)
                .min(height / 2.0)
                .min(ear_slot),
            radius: (height * 0.375).min(MAX_RADIUS),
        }
    }

    /// The notch that fills a window of this size.
    pub fn fitting(window_width: f32, height: f32, ears: bool) -> Self {
        let slot = if ears { EAR } else { 0.0 };
        Self::new((window_width - 2.0 * slot).max(0.0), height, ears)
    }

    pub fn window_size(&self) -> (f32, f32) {
        (self.body_width + 2.0 * self.ear_slot, self.height)
    }

    /// Too short to show: nothing should draw or take clicks.
    pub fn is_hidden(&self) -> bool {
        self.height < 1.0
    }
}

/// How far the open notch's page drops into place as it fades in, at most.
pub const SETTLE: f32 = 6.0;

/// How much of the open notch's page shows in a notch `height` tall, for a page at least `floor`
/// tall: 0 to 1. Opening, it fades in over the second half of the growth, so the shape leads and
/// the page arrives as it lands; folding, it is gone within the first quarter, before the shape
/// has shrunk under it. A page turn, never shorter than `floor`, doesn't fade it.
pub fn page_shown(height: f32, floor: f32, opening: bool) -> f32 {
    let share = height / floor.max(1.0);
    if opening {
        smoothstep(0.45, 1.0, share)
    } else {
        smoothstep(0.72, 0.98, share)
    }
}

/// How much of the peek's line shows in a notch `height` tall, for a peek `peek` tall: whole at the
/// peek's size, fading in over the last of a fold from open onto the peek.
pub fn peek_shown(height: f32, peek: f32) -> f32 {
    1.0 - smoothstep(peek + 6.0, peek + 30.0, height)
}

/// How much of a list shows in a notch `height` tall, which is `base` tall without it and `full`
/// with it: it fades in as the notch opens around it, and out as the notch closes over it.
pub fn list_shown(height: f32, base: f32, full: f32) -> f32 {
    smoothstep(0.35, 1.0, (height - base) / (full - base).max(1.0))
}

fn smoothstep(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_leaves_room_for_an_ear_each_side() {
        let n = Notch::new(200.0, 32.0, true);
        assert_eq!(n.window_size(), (200.0 + 2.0 * EAR, 32.0));
        assert_eq!(Notch::fitting(200.0 + 2.0 * EAR, 32.0, true), n);
        assert_eq!(Notch::new(200.0, 32.0, false).window_size(), (200.0, 32.0));
    }

    #[test]
    fn ears_and_corners_shrink_with_a_short_notch() {
        let sliding = Notch::new(200.0, 6.0, true);
        assert_eq!(sliding.ear, 3.0);
        assert_eq!(Notch::new(200.0, 32.0, true).ear, MIN_EAR);
        assert!(sliding.radius <= sliding.height / 2.0);
        let tray = Notch::new(400.0, 118.0, true);
        assert_eq!((tray.ear, tray.radius), (EAR, MAX_RADIUS));
    }

    #[test]
    fn a_spring_overshooting_past_closed_stays_hidden_and_sane() {
        let n = Notch::new(200.0, -3.0, true);
        assert!(n.is_hidden());
        assert_eq!((n.height, n.ear, n.radius), (0.0, 0.0, 0.0));
        assert!(!Notch::new(200.0, 1.0, true).is_hidden());
    }

    #[test]
    fn the_page_arrives_late_opening_and_leaves_early_folding() {
        let floor = 152.0;
        assert_eq!(page_shown(40.0, floor, true), 0.0);
        assert!(page_shown(100.0, floor, true) < 0.5, "the shape leads");
        assert_eq!(page_shown(floor, floor, true), 1.0);
        assert_eq!(page_shown(floor * 1.1, floor, true), 1.0, "overshooting");
        assert_eq!(page_shown(floor, floor, false), 1.0);
        assert_eq!(
            page_shown(floor * 0.7, floor, false),
            0.0,
            "gone a third of the way in"
        );
        assert!(page_shown(floor * 0.9, floor, false) < page_shown(floor * 0.9, floor, true));
    }

    #[test]
    fn the_peek_line_gives_way_as_the_notch_grows() {
        assert_eq!(peek_shown(32.0, 32.0), 1.0);
        assert_eq!(peek_shown(20.0, 32.0), 1.0);
        assert!((0.0..1.0).contains(&peek_shown(50.0, 32.0)));
        assert_eq!(peek_shown(70.0, 32.0), 0.0);
    }
}
