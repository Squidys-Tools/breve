//! A headset's turntable: [`FRAMES`] views a full turn apart, starting from the hero view, drawn
//! by [`render`](super::render). It plays once as the headset connects, easing out onto the hero
//! view.

use std::time::Duration;

pub const FRAMES: usize = 24;
/// How long the turn takes.
pub const SPIN: Duration = Duration::from_millis(1400);

/// The frame to show `elapsed` into the spin, and whether it is still turning.
pub fn frame_at(elapsed: Duration) -> (usize, bool) {
    if elapsed >= SPIN {
        return (0, false);
    }
    let t = elapsed.as_secs_f32() / SPIN.as_secs_f32();
    let eased = 1.0 - (1.0 - t).powi(3);
    ((eased * FRAMES as f32).round() as usize % FRAMES, true)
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
        assert_eq!(seen.len(), FRAMES, "every view shows once on the way round");
        let forward = frames.windows(2).all(|w| w[1] >= w[0] || w[1] == 0);
        assert!(forward, "it only turns one way");
        let early = frame_at(SPIN / 4).0;
        assert!(early > FRAMES / 3, "it starts fast and slows down: {early}");
    }
}
