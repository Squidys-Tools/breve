//! Magnify's rules, after Droppy's: a glass that shows the part of the screen under the pointer,
//! larger. The scroll wheel zooms it and, with Control, resizes it. It is a drop of glass: moved, it
//! stretches the way it goes.

pub mod soft;

use std::f32::consts::TAU;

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

/// Points round the glass: what a glass takes.
const POINTS: usize = 64;
/// How much longer the glass is for each of its own lengths it is behind, and at most.
const STRETCH: (f32, f32) = (0.4, 0.09);

/// The outline round the middle of a glass `diameter` across that has moved on by `lag` from where
/// it would rest: longer that way, and narrower across it by as much.
pub fn outline(diameter: f32, lag: (f32, f32)) -> Vec<(f32, f32)> {
    let far = lag.0.hypot(lag.1);
    let stretch = (far / diameter.max(1.0) * STRETCH.0).min(STRETCH.1);
    let way = match far > 0.0 {
        true => (lag.0 / far, lag.1 / far),
        false => (1.0, 0.0),
    };
    let radius = diameter / 2.0;
    let (long, short) = (radius * (1.0 + stretch), radius * (1.0 - stretch));
    (0..POINTS)
        .map(|at| {
            let (sin, cos) = (at as f32 / POINTS as f32 * TAU).sin_cos();
            let (along, across) = (cos * long, sin * short);
            (
                way.0 * along - way.1 * across,
                way.1 * along + way.0 * across,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn it_is_round_at_rest_and_stretches_the_way_it_goes() {
        for (x, y) in outline(200.0, (0.0, 0.0)) {
            assert!((x.hypot(y) - 100.0).abs() < 0.01);
        }
        // Thrown down and to the right, however far.
        let thrown = outline(200.0, (900.0, 900.0));
        let reach = |way: (f32, f32)| {
            (thrown.iter())
                .map(|(x, y)| (x * way.0 + y * way.1) / way.0.hypot(way.1))
                .fold(0.0, f32::max)
        };
        assert!((reach((1.0, 1.0)) - 109.0).abs() < 0.5);
        assert!((reach((1.0, -1.0)) - 91.0).abs() < 0.5);
    }
}
