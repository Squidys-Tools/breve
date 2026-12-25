//! How the glass bends and lights what is under it, after Droppy's: an even zoom over its middle,
//! then a band that squeezes the rest of the way, so text streaks round the edge, up to a faint
//! light line. Past the line the glass carries on a little under a soft haze, showing the screen a
//! little further out, and fades into it with no edge. Lengths are shares of the radius.
//! Drawn on the CPU from the pixels read off the screen.

/// Where the squeeze starts and ends.
const SQUEEZE: (f32, f32) = (0.88, 1.0);
/// How much further out than its own place the glass past its line shows the screen, at most.
const LIFT: f32 = 0.03;
/// How far past its line the glass reaches.
const SPILL: f32 = 0.15;
/// The most samples of the screen one pixel averages where the edge squeezes, so it streaks
/// rather than shimmers.
const BLEND: usize = 2;
/// How bright the thin line just inside the edge is, and how dark the haze past it.
const GLEAM: f32 = 0.06;
const HAZE: f32 = 0.09;

/// How many pixels the glass reaches past its line, for a glass `side` pixels across.
pub fn margin(side: u32) -> u32 {
    (SPILL * side as f32 / 2.0 + 1.0).ceil() as u32
}

/// How far from the pointer, on the screen, the glass shows what is `distance` from its middle.
fn reach(distance: f32, radius: f32, zoom: f32) -> f32 {
    let out = distance / radius;
    let past = smoother(out, 0.97, 1.05) * (1.0 - smoother(out, 1.05, 1.0 + SPILL));
    distance / zoom
        + (distance - distance / zoom) * smoother(out, SQUEEZE.0, SQUEEZE.1)
        + radius * LIFT * past
}

/// The haze and the light line over `color` (B, G, R), `inside` pixels inside the glass's line
/// (less than nothing past it).
fn light(color: &mut [f32; 3], inside: f32, radius: f32) {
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

/// A reading of the screen: top-down rows, four bytes a pixel in B, G, R, A order.
pub struct Screen<'a> {
    pub width: u32,
    pub height: u32,
    pub bgra: &'a [u8],
}

impl Screen<'_> {
    fn at(&self, x: i64, y: i64) -> [f32; 3] {
        let x = x.clamp(0, i64::from(self.width) - 1) as usize;
        let y = y.clamp(0, i64::from(self.height) - 1) as usize;
        let at = (y * self.width as usize + x) * 4;
        match self.bgra.get(at..at + 3) {
            Some(&[b, g, r]) => [f32::from(b), f32::from(g), f32::from(r)],
            _ => [0.0; 3],
        }
    }

    /// The colour at (`x`, `y`) in pixels, blended between the four around it.
    fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let (left, top) = ((x - 0.5).floor(), (y - 0.5).floor());
        let (fx, fy) = (x - 0.5 - left, y - 0.5 - top);
        let (left, top) = (left as i64, top as i64);
        let corners = [
            (self.at(left, top), (1.0 - fx) * (1.0 - fy)),
            (self.at(left + 1, top), fx * (1.0 - fy)),
            (self.at(left, top + 1), (1.0 - fx) * fy),
            (self.at(left + 1, top + 1), fx * fy),
        ];
        let mut color = [0.0; 3];
        for (corner, weight) in corners {
            for (sum, channel) in color.iter_mut().zip(corner) {
                *sum += channel * weight;
            }
        }
        color
    }
}

/// The lens as BGRA pixels with straight alpha, as GPUI draws them: the part of `screen` around
/// `center` (its pixels) at `zoom` times, in a circle `size` pixels across with its edge bent and
/// lit, and clear beyond. The picture is `margin(size)` wider than the circle on every side, for
/// the glass that spills past it.
pub fn render(screen: &Screen, center: (f32, f32), zoom: f32, size: u32) -> Vec<u8> {
    let size = size.max(1);
    let full = size + 2 * margin(size);
    let radius = size as f32 / 2.0;
    let middle = full as f32 / 2.0;
    let mut out = vec![0u8; full as usize * full as usize * 4];
    if screen.width == 0 || screen.height == 0 {
        return out;
    }
    for row in 0..full {
        for column in 0..full {
            let (dx, dy) = (column as f32 + 0.5 - middle, row as f32 + 0.5 - middle);
            let distance = (dx * dx + dy * dy).sqrt();
            let inside = radius - distance;
            let coverage = (inside + radius * SPILL + 0.5).clamp(0.0, 1.0);
            if coverage == 0.0 {
                continue;
            }
            // Where the edge squeezes more than a screen pixel into one of the glass's, it is
            // averaged across the squeeze.
            let span = reach(distance + 0.5, radius, zoom)
                - reach((distance - 0.5).max(0.0), radius, zoom);
            let samples = (span.ceil() as usize).clamp(1, BLEND);
            let mut color = [0.0; 3];
            for sample in 0..samples {
                let step = (sample as f32 + 0.5) / samples as f32 - 0.5;
                let along = match distance > 0.0 {
                    true => reach((distance + step).max(0.0), radius, zoom) / distance,
                    false => 1.0 / zoom,
                };
                let one = screen.sample(center.0 + dx * along, center.1 + dy * along);
                for (total, channel) in color.iter_mut().zip(one) {
                    *total += channel / samples as f32;
                }
            }
            light(&mut color, inside, radius);
            let at = (row as usize * full as usize + column as usize) * 4;
            for (byte, channel) in out[at..at + 3].iter_mut().zip(color) {
                *byte = channel.round().clamp(0.0, 255.0) as u8;
            }
            out[at + 3] = (coverage * 255.0).round() as u8;
        }
    }
    out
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
