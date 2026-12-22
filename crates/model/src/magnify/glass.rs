//! How the glass bends and lights what is under it, after Droppy's: an even zoom over its middle,
//! then a band that squeezes the rest of the way, so text streaks round the edge, up to a faint
//! light line. Past the line the glass carries on a little under a soft haze, showing the screen a
//! little further out, and fades into it with no edge. Lengths are shares of the radius.

/// Where the squeeze starts and ends.
const SQUEEZE: (f32, f32) = (0.88, 1.0);
/// How much further out than its own place the glass past its line shows the screen, at most.
const LIFT: f32 = 0.03;
/// How far past its line the glass reaches.
pub(super) const SPILL: f32 = 0.15;
/// The most samples of the screen one pixel averages where the edge squeezes, so it streaks
/// rather than shimmers.
pub(super) const BLEND: usize = 2;
/// How bright the thin line just inside the edge is, and how dark the haze past it.
const GLEAM: f32 = 0.06;
const HAZE: f32 = 0.09;

/// How many pixels the glass reaches past its line, for a glass `side` pixels across.
pub fn margin(side: u32) -> u32 {
    (SPILL * side as f32 / 2.0 + 1.0).ceil() as u32
}

/// How far from the pointer, on the screen, the glass shows what is `distance` from its middle.
pub(super) fn reach(distance: f32, radius: f32, zoom: f32) -> f32 {
    let out = distance / radius;
    let past = smoother(out, 0.97, 1.05) * (1.0 - smoother(out, 1.05, 1.0 + SPILL));
    distance / zoom
        + (distance - distance / zoom) * smoother(out, SQUEEZE.0, SQUEEZE.1)
        + radius * LIFT * past
}

/// The haze and the light line over `color` (B, G, R), `inside` pixels inside the glass's line
/// (less than nothing past it).
pub(super) fn light(color: &mut [f32; 3], inside: f32, radius: f32) {
    let past = (-inside / (SPILL * radius).max(1.0) - 0.2) / 0.17;
    toward(color, 0.0, HAZE * (-past * past).exp());
    let gleam = (inside / (radius * 0.03).max(1.0) - 1.3) / 0.6;
    toward(color, 255.0, GLEAM * (-gleam * gleam).exp());
}

/// 0 up to `from`, 1 from `to`, and an S between with no jump in its slope at either end.
fn smoother(out: f32, from: f32, to: f32) -> f32 {
    let t = ((out - from) / (to - from)).clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn toward(color: &mut [f32; 3], target: f32, amount: f32) {
    for channel in color {
        *channel += (target - *channel) * amount.min(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_even_then_squeezes_up_to_its_line_and_spills_past_it() {
        let (radius, zoom) = (100.0, 2.0);
        let reach = |at: f32| reach(at, radius, zoom);
        let slope = |at: f32| reach(at + 0.5) - reach(at - 0.5);
        assert!((slope(1.0) - 1.0 / zoom).abs() < 0.01, "even in the middle");
        assert!(
            (slope(80.0) - 1.0 / zoom).abs() < 0.01,
            "and out to the band"
        );
        assert!(slope(93.0) > 3.0, "the band squeezes");
        assert!(
            (reach(radius) - radius).abs() < 1.0,
            "to meet the screen at the line"
        );
        assert!(
            reach(105.0) > 107.0,
            "past it the glass shows a little further out"
        );
        let edge = radius * (1.0 + SPILL);
        assert!(
            (reach(edge) - edge).abs() < 1e-3,
            "then fades into the screen"
        );
    }

    #[test]
    fn the_reach_never_turns_back() {
        for zoom in [1.5, 2.0, 8.0] {
            let mut last = 0.0;
            for step in 1..=1200 {
                let now = reach(step as f32 / 10.0, 100.0, zoom);
                assert!(now >= last, "at {step} with zoom {zoom}");
                last = now;
            }
        }
    }
}
