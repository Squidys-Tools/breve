//! A headset's turntable: one turn from the hero view, easing out back onto it, drawn by
//! [`render`](super::render) as [`FRAMES`] frames, one for each of a 60 Hz display's over the
//! [`SPIN`]: the slow end of the turn moves a little each frame, not in jumps between views.

use std::time::Duration;

/// How long the turn takes.
pub const SPIN: Duration = Duration::from_millis(1400);
pub const FRAMES: usize = 84;

/// How far the model has turned, in degrees past the hero view, at frame `index`.
pub fn turn(index: usize) -> f32 {
    let t = index as f32 / FRAMES as f32;
    360.0 * (1.0 - (1.0 - t).powi(3))
}

/// The frame to show `elapsed` into the spin, and whether it is still turning.
pub fn frame_at(elapsed: Duration) -> (usize, bool) {
    if elapsed >= SPIN {
        return (0, false);
    }
    let t = elapsed.as_secs_f32() / SPIN.as_secs_f32();
    ((t * FRAMES as f32).round() as usize % FRAMES, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_turn_easing_out_onto_the_hero_view() {
        assert_eq!(frame_at(Duration::ZERO), (0, true));
        assert_eq!(frame_at(SPIN), (0, false));
        assert_eq!(frame_at(SPIN * 3), (0, false));
        let frames: Vec<usize> = (0..140)
            .map(|ms| frame_at(Duration::from_millis(ms * 10)).0)
            .collect();
        let mut seen: Vec<usize> = frames.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), FRAMES, "every frame shows on the way round");
        assert!(frames.windows(2).all(|w| w[1] >= w[0] || w[1] == 0));
        assert_eq!(turn(0), 0.0);
        assert!(turn(FRAMES / 4) > 180.0, "it starts fast");
        let last = turn(FRAMES) - turn(FRAMES - 1);
        assert!(last < 0.1, "and settles in steps too small to see: {last}");
    }
}
