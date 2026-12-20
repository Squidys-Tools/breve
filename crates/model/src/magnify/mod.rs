//! Magnify's rules, after Droppy's: a glass that shows the part of the screen under the pointer,
//! larger. The scroll wheel zooms it and, with Control, resizes it; its look is one of [`Style`].
//! Drawing is a plain function from the pixels read off the screen to the lens's own, so it is
//! tested without a window.

mod style;

use style::Spot;
pub use style::Style;

const ZOOM: (f32, f32, f32) = (1.5, 2.0, 8.0);
const DIAMETER: (f32, f32, f32) = (120.0, 240.0, 480.0);
/// One notch of the wheel: a tenth more or less zoom, twenty logical pixels more or less glass.
const ZOOM_PER_NOTCH: f32 = 1.1;
const SIZE_PER_NOTCH: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    zoom: f32,
    diameter: f32,
    style: Style,
}

impl Default for Lens {
    fn default() -> Self {
        Lens {
            zoom: ZOOM.1,
            diameter: DIAMETER.1,
            style: Style::default(),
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

    pub fn style(&self) -> Style {
        self.style
    }

    pub fn set_style(&mut self, style: Style) {
        self.style = style;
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
/// `center` (its pixels) at `zoom` times, in a circle `size` pixels across, bent and lit as `style`
/// has it, over its shadow, and clear beyond. The picture is `style.margin(size)` wider than the
/// circle on every side, for the shadow or the glass that spills past it; the shadow is drawn
/// here, not by GPUI, so the glass over it is never darkened by it.
pub fn render(screen: &Screen, center: (f32, f32), zoom: f32, style: Style, size: u32) -> Vec<u8> {
    let size = size.max(1);
    let margin = style.margin(size);
    let full = size + 2 * margin;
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
            let coverage = (inside + radius * style.spill() + 0.5).clamp(0.0, 1.0);
            let (under, around) = match margin > 0 {
                true => style.around(dx, dy, radius),
                false => (0.0, 0.0),
            };
            let alpha = coverage + around * (1.0 - coverage);
            let at = (row as usize * full as usize + column as usize) * 4;
            if coverage == 0.0 {
                out[at..at + 3].fill(under.round() as u8);
                out[at + 3] = (alpha * 255.0).round() as u8;
                continue;
            }
            // Where the edge squeezes more than a screen pixel into one of the glass's, it is
            // averaged across the squeeze, so what it shows streaks rather than shimmers.
            let span = style.reach(distance + 0.5, radius, zoom)
                - style.reach((distance - 0.5).max(0.0), radius, zoom);
            let samples = (span.ceil() as usize).clamp(1, style.blend());
            let mut color = [0.0; 3];
            for sample in 0..samples {
                let step = (sample as f32 + 0.5) / samples as f32 - 0.5;
                let one = look(
                    screen,
                    center,
                    (dx, dy),
                    (distance + step).max(0.0),
                    style,
                    radius,
                    zoom,
                );
                for (total, channel) in color.iter_mut().zip(one) {
                    *total += channel / samples as f32;
                }
            }
            let spot = Spot {
                dx,
                dy,
                inside,
                radius,
            };
            style.light(&mut color, &spot);
            // Over what lies around the glass, kept as straight alpha.
            let beneath = under * around * (1.0 - coverage);
            for (byte, channel) in out[at..at + 3].iter_mut().zip(color) {
                *byte = ((channel * coverage + beneath) / alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            out[at + 3] = (alpha * 255.0).round() as u8;
        }
    }
    out
}

/// The colour the glass shows at `offset` from its middle, as if that pixel were `distance` out:
/// what `style` reaches there, with red and blue apart where it has a fringe.
fn look(
    screen: &Screen,
    center: (f32, f32),
    offset: (f32, f32),
    distance: f32,
    style: Style,
    radius: f32,
    zoom: f32,
) -> [f32; 3] {
    let length = (offset.0 * offset.0 + offset.1 * offset.1).sqrt();
    let along = if length > 0.0 {
        style.reach(distance, radius, zoom) / length
    } else {
        1.0 / zoom
    };
    let at = |spread: f32| {
        let along = along * (1.0 + spread);
        screen.sample(center.0 + offset.0 * along, center.1 + offset.1 * along)
    };
    let fringe = style.fringe(distance, radius);
    if fringe > 0.0 {
        [at(-fringe)[0], at(0.0)[1], at(fringe)[2]]
    } else {
        at(0.0)
    }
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

    fn draw(screen: &Screen, center: (f32, f32), zoom: f32, style: Style, size: u32) -> Drawn {
        let margin = style.margin(size);
        Drawn {
            bgra: render(screen, center, zoom, style, size),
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
        let lens = draw(&screen, (50.0, 50.0), 2.0, Style::Lens, size);
        // Ten pixels right of the middle of the lens is five pixels right of the pointer.
        let middle = pixel(&lens, 20, 20);
        let right = pixel(&lens, 30, 20);
        assert_eq!(middle[3], 255);
        assert!((i32::from(right[0]) - i32::from(middle[0]) - 5).abs() <= 1);
        assert_eq!(right[1], middle[1]);
    }

    #[test]
    fn the_corners_are_clear_and_the_rim_is_lit() {
        let bgra = vec![0u8; 100 * 100 * 4];
        let screen = Screen {
            width: 100,
            height: 100,
            bgra: &bgra,
        };
        let size = 40;
        let lens = draw(&screen, (50.0, 50.0), 2.0, Style::Lens, size);
        assert_eq!(pixel(&lens, 0, 0), [0, 0, 0, 0]);
        assert!(pixel(&lens, 20, 0)[0] > 60, "the rim lightens black");
        assert_eq!(pixel(&lens, 20, 20)[0], 0, "the middle doesn't");
    }

    #[test]
    fn the_shadow_falls_around_the_glass_and_never_over_it() {
        let bgra = vec![255u8; 200 * 200 * 4];
        let screen = Screen {
            width: 200,
            height: 200,
            bgra: &bgra,
        };
        let size = 100;
        for style in [Style::Lens, Style::Deep] {
            let lens = draw(&screen, (100.0, 100.0), 2.0, style, size);
            assert!(lens.margin > 0, "{style:?} has a shadow");
            assert_eq!(
                pixel(&lens, 50, 75),
                [255, 255, 255, 255],
                "{style:?} under the glass"
            );
            let below = pixel(&lens, 50, size + 1);
            assert!(below[3] > 0 && below[0] == 0, "{style:?} shadow {below:?}");
        }
        assert_eq!(Style::Seamless.margin(size), 0);
        let ring = draw(&screen, (100.0, 100.0), 2.0, Style::Ring, size);
        assert!(
            ring.margin > 0 && ring.margin < size / 10,
            "Ring has only an outline"
        );
        assert_eq!(
            pixel(&ring, 50, 50),
            [255, 255, 255, 255],
            "which leaves the middle alone"
        );
        let line = pixel(&ring, 50, size);
        assert!(line[3] > 0, "and lies on the edge, {line:?}");
    }

    #[test]
    fn a_lens_at_the_screen_edge_repeats_the_edge() {
        let bgra = ramp(10, 10);
        let screen = Screen {
            width: 10,
            height: 10,
            bgra: &bgra,
        };
        let lens = draw(&screen, (0.0, 5.0), 2.0, Style::Lens, 20);
        let far_left = pixel(&lens, 2, 10);
        assert_eq!(far_left[0], 0);
        assert_eq!(far_left[3], 255);
    }

    #[test]
    fn every_look_magnifies_the_middle_by_the_zoom() {
        let bgra = ramp(256, 256);
        let screen = Screen {
            width: 256,
            height: 256,
            bgra: &bgra,
        };
        let size = 200;
        for number in 1..=Style::count() {
            let Some(style) = Style::numbered(number) else {
                panic!("no look numbered {number}");
            };
            let lens = draw(&screen, (128.0, 128.0), 2.0, style, size);
            let middle = pixel(&lens, 100, 100);
            let right = pixel(&lens, 110, 100);
            let step = i32::from(right[0]) - i32::from(middle[0]);
            assert!((step - 5).abs() <= 1, "{style:?} moved {step}");
        }
    }

    #[test]
    fn every_look_bends_more_toward_its_edge() {
        let bgra = ramp(256, 256);
        let screen = Screen {
            width: 256,
            height: 256,
            bgra: &bgra,
        };
        let size = 100;
        for number in 1..=Style::count() {
            let Some(style) = Style::numbered(number) else {
                panic!("no look numbered {number}");
            };
            let lens = draw(&screen, (100.0, 100.0), 4.0, style, size);
            // Halfway down, 46.5 pixels right of the middle: the rim shades blue and green alike,
            // so their ratio still tells how far right on the screen it shows.
            let edge = pixel(&lens, size - 4, size / 2);
            let reach = f32::from(edge[0]) * 100.0 / f32::from(edge[1]) - 100.0;
            let expected = style.reach(46.5, 50.0, 4.0);
            assert!((reach - expected).abs() <= 1.5, "{style:?} reached {reach}");
            assert!(expected > 46.5 / 4.0 * 1.4, "{style:?} bends");
        }
    }
}
