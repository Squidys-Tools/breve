//! Magnify's rules, after Droppy's: a glass that shows the part of the screen under the pointer,
//! larger. The scroll wheel zooms it and, with Control, resizes it. Drawing is a plain function
//! from the pixels read off the screen to the lens's own, so it is tested without a window.

mod glass;

pub use glass::margin;

const ZOOM: (f32, f32, f32) = (1.5, 2.0, 8.0);
const DIAMETER: (f32, f32, f32) = (120.0, 240.0, 480.0);
/// One notch of the wheel: a tenth more or less zoom, twenty logical pixels more or less glass.
const ZOOM_PER_NOTCH: f32 = 1.1;
const SIZE_PER_NOTCH: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    zoom: f32,
    diameter: f32,
}

impl Default for Lens {
    fn default() -> Self {
        Lens {
            zoom: ZOOM.1,
            diameter: DIAMETER.1,
        }
    }
}

impl Lens {
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Across the glass, in logical pixels.
    pub fn diameter(&self) -> f32 {
        self.diameter
    }

    /// The wheel turned `notches` (positive away from the user, which magnifies more); `resize`
    /// grows the glass in place of the zoom.
    pub fn scroll(&mut self, notches: f32, resize: bool) {
        if resize {
            self.diameter =
                (self.diameter + notches * SIZE_PER_NOTCH).clamp(DIAMETER.0, DIAMETER.2);
        } else {
            self.zoom = (self.zoom * ZOOM_PER_NOTCH.powf(notches)).clamp(ZOOM.0, ZOOM.2);
        }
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
            let coverage = (inside + radius * glass::SPILL + 0.5).clamp(0.0, 1.0);
            if coverage == 0.0 {
                continue;
            }
            // Where the edge squeezes more than a screen pixel into one of the glass's, it is
            // averaged across the squeeze.
            let span = glass::reach(distance + 0.5, radius, zoom)
                - glass::reach((distance - 0.5).max(0.0), radius, zoom);
            let samples = (span.ceil() as usize).clamp(1, glass::BLEND);
            let mut color = [0.0; 3];
            for sample in 0..samples {
                let step = (sample as f32 + 0.5) / samples as f32 - 0.5;
                let along = match distance > 0.0 {
                    true => glass::reach((distance + step).max(0.0), radius, zoom) / distance,
                    false => 1.0 / zoom,
                };
                let one = screen.sample(center.0 + dx * along, center.1 + dy * along);
                for (total, channel) in color.iter_mut().zip(one) {
                    *total += channel / samples as f32;
                }
            }
            glass::light(&mut color, inside, radius);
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

    /// A screen whose blue channel is its column and green its row.
    fn ramp(width: u32, height: u32) -> Vec<u8> {
        let mut bgra = Vec::new();
        for y in 0..height {
            for x in 0..width {
                bgra.extend([x as u8, y as u8, 0, 255]);
            }
        }
        bgra
    }

    /// The lens, with its picture's width, and where the circle starts in it.
    struct Drawn {
        bgra: Vec<u8>,
        full: u32,
        margin: u32,
    }

    fn draw(screen: &Screen, center: (f32, f32), zoom: f32, size: u32) -> Drawn {
        let margin = margin(size);
        Drawn {
            bgra: render(screen, center, zoom, size),
            full: size + 2 * margin,
            margin,
        }
    }

    /// The pixel at (`x`, `y`) from the corner of the circle's square.
    fn pixel(lens: &Drawn, x: u32, y: u32) -> [u8; 4] {
        let at = (((y + lens.margin) * lens.full + x + lens.margin) * 4) as usize;
        [
            lens.bgra[at],
            lens.bgra[at + 1],
            lens.bgra[at + 2],
            lens.bgra[at + 3],
        ]
    }

    #[test]
    fn the_wheel_zooms_and_with_control_resizes_within_limits() {
        let mut lens = Lens::default();
        lens.scroll(1.0, false);
        assert!((lens.zoom() - 2.2).abs() < 1e-4);
        lens.scroll(100.0, false);
        assert_eq!(lens.zoom(), 8.0);
        lens.scroll(-100.0, false);
        assert_eq!(lens.zoom(), 1.5);
        assert_eq!(lens.diameter(), 240.0);
        lens.scroll(2.0, true);
        assert_eq!(lens.diameter(), 280.0);
        lens.scroll(-100.0, true);
        assert_eq!(lens.diameter(), 120.0);
        assert_eq!(lens.zoom(), 1.5, "resizing leaves the zoom alone");
    }

    #[test]
    fn the_middle_shows_the_pointer_and_the_sides_show_it_closer_in() {
        let (width, height) = (100, 100);
        let bgra = ramp(width, height);
        let screen = Screen {
            width,
            height,
            bgra: &bgra,
        };
        let size = 40;
        let lens = draw(&screen, (50.0, 50.0), 2.0, size);
        // Ten pixels right of the middle of the lens is five pixels right of the pointer.
        let middle = pixel(&lens, 20, 20);
        let right = pixel(&lens, 30, 20);
        assert_eq!(middle[3], 255);
        assert!((i32::from(right[0]) - i32::from(middle[0]) - 5).abs() <= 1);
        assert_eq!(right[1], middle[1]);
    }

    #[test]
    fn the_glass_spills_past_its_line_under_a_faint_haze_and_leaves_the_corners_clear() {
        let bgra = vec![255u8; 200 * 200 * 4];
        let screen = Screen {
            width: 200,
            height: 200,
            bgra: &bgra,
        };
        let size = 100;
        let lens = draw(&screen, (100.0, 100.0), 2.0, size);
        assert_eq!(pixel(&lens, 50, 50), [255, 255, 255, 255], "the middle");
        let spill = pixel(&lens, 50, size + 1);
        assert!(
            spill[3] == 255 && spill[0] < 255 && spill[0] > 220,
            "past the line, {spill:?}"
        );
        assert_eq!(lens.bgra[3], 0, "the corner");
    }

    #[test]
    fn a_lens_at_the_screen_edge_repeats_the_edge() {
        let bgra = ramp(10, 10);
        let screen = Screen {
            width: 10,
            height: 10,
            bgra: &bgra,
        };
        let lens = draw(&screen, (0.0, 5.0), 2.0, 20);
        let far_left = pixel(&lens, 2, 10);
        assert_eq!(far_left[0], 0);
        assert_eq!(far_left[3], 255);
    }

    #[test]
    fn it_magnifies_the_middle_by_the_zoom_and_bends_more_toward_its_edge() {
        let bgra = ramp(256, 256);
        let screen = Screen {
            width: 256,
            height: 256,
            bgra: &bgra,
        };
        let lens = draw(&screen, (128.0, 128.0), 2.0, 200);
        let step = i32::from(pixel(&lens, 110, 100)[0]) - i32::from(pixel(&lens, 100, 100)[0]);
        assert!((step - 5).abs() <= 1, "moved {step}");
        let size = 100;
        let lens = draw(&screen, (100.0, 100.0), 4.0, size);
        // Halfway down, 46.5 pixels right of the middle: the light line shades blue and green
        // alike, so their ratio still tells how far right on the screen it shows.
        let edge = pixel(&lens, size - 4, size / 2);
        let reach = f32::from(edge[0]) * 100.0 / f32::from(edge[1]) - 100.0;
        let expected = glass::reach(46.5, 50.0, 4.0);
        assert!((reach - expected).abs() <= 1.5, "reached {reach}");
        assert!(expected > 46.5 / 4.0 * 1.4, "bends");
    }
}
