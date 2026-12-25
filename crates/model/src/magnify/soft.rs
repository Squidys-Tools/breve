//! The magnifier's soft edge, measured off Droppy's own picture of its lens: an even zoom over the
//! middle, then a wide band that squeezes the rest of the way, so text streaks round the edge. There is
//! no line at the end of it, only a faint shade, and the glass carries on a little past that, showing
//! the screen a little further out. Lengths are shares of the radius. Drawn on the CPU from the pixels
//! read off the screen.

/// Where the squeeze starts and ends.
const SQUEEZE: (f32, f32) = (0.835, 1.01);
/// How much further out than its own place the glass past its end shows the screen, at most, and
/// where that starts and is most.
const LIFT: f32 = 0.06;
const LIFTED: (f32, f32) = (0.99, 1.06);
/// How far past its end the glass reaches, and where it starts to give way to the screen. Bending
/// back to meet it instead would show what is there twice, once mirrored.
const SPILL: f32 = 0.075;
const FADES: f32 = 1.035;
/// The most samples of the screen one pixel averages where the edge squeezes, so it streaks
/// rather than shimmers.
const BLEND: usize = 4;
/// The shade at its end and the glow just inside: how strong, where, and how wide.
const SHADE: (f32, f32, f32) = (0.07, 1.0, 0.03);
const GLOW: (f32, f32, f32) = (0.04, 0.95, 0.02);

/// How many pixels the glass reaches past its line, for a glass `side` pixels across.
pub fn margin(side: u32) -> u32 {
    (SPILL * side as f32 / 2.0 + 1.0).ceil() as u32
}

/// How far from the pointer, on the screen, the glass shows what is `distance` from its middle.
fn reach(distance: f32, radius: f32, zoom: f32) -> f32 {
    let out = distance / radius;
    let past = eased(out, LIFTED.0, LIFTED.1);
    distance / zoom
        + (distance - distance / zoom) * eased(out, SQUEEZE.0, SQUEEZE.1)
        + radius * LIFT * past
}

/// The shade and the glow over `color` (B, G, R), `out` from the middle.
fn light(color: &mut [f32; 3], out: f32) {
    let near = |(strong, at, wide): (f32, f32, f32)| {
        let off = (out - at) / wide;
        strong * (-off * off).exp()
    };
    toward(color, 0.0, near(SHADE));
    toward(color, 255.0, near(GLOW));
}

/// 0 up to `from`, 1 from `to`, and eased between.
fn eased(out: f32, from: f32, to: f32) -> f32 {
    let t = ((out - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
            let coverage = 1.0 - eased(distance / radius, FADES, 1.0 + SPILL);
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
            light(&mut color, distance / radius);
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
    fn it_shows_the_screen_where_droppys_does() {
        // Read off the straight edge of the page in its picture, at that zoom.
        let zoom = 1.0 / 0.554;
        for (out, from) in [
            (0.70, 0.388),
            (0.80, 0.443),
            (0.90, 0.609),
            (0.935, 0.754),
            (0.97, 0.907),
            (0.99, 0.977),
            (1.03, 1.083),
        ] {
            let at = reach(out * 100.0, 100.0, zoom) / 100.0;
            assert!((at - from).abs() < 0.03, "{out}: {at}, not {from}");
        }
    }

    #[test]
    fn the_reach_never_turns_back() {
        for zoom in [1.5, 2.0, 8.0] {
            let mut last = 0.0;
            for step in 1..=1100 {
                let now = reach(step as f32 / 10.0, 100.0, zoom);
                assert!(now >= last, "at {step} with zoom {zoom}");
                last = now;
            }
        }
    }
}
