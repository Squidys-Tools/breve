//! Where the ring's drop of glass goes, and the petals the lens draws round the file's, which the drop
//! runs into as it passes.

use std::f32::consts::TAU;
use std::time::Instant;

use gpui::{App, Pixels, Point, point, px};

use super::{RingView, TO};
use crate::backdrop::A_FRAME_BEHIND;
use crate::quick_convert::petal::{CORNER, HALF_GAP, HUB, INNER, OUTER};
use model::glide::{Glide, Place};
use model::petal::Floating;
use model::ring_menu::{middle, reveal};

/// How far the petals run into the middle as they leave it, and the drop into the
/// petals it passes.
const JOINS: f32 = 30.0;
const RUNS: f32 = 17.0;

/// How near the glass comes to a petal, radians, before the petal's words show over it.
const NEAR: f32 = 0.16;

impl RingView {
    /// Send the glass out to the lit petal, the short way round if it is out already, or back into
    /// the middle.
    pub(super) fn send_glass(&mut self) {
        let now = self.glide.place();
        let Some(at) = self.lit else {
            return self.glide.to(Place {
                top: 0.0,
                height: 0.0,
                ..now
            });
        };
        let count = self.ring.choices().len().max(1);
        let turn = TAU * 100.0;
        let width = turn / count as f32;
        let mut place = Place {
            left: middle(at, count) * 100.0 - width / 2.0,
            top: 100.0,
            width,
            height: 0.0,
        };
        if now.top + now.height < 15.0 {
            self.glide = Glide::new(Place {
                top: now.top,
                height: now.height,
                ..place
            });
        } else {
            let off = now.left + now.width / 2.0 - (place.left + width / 2.0);
            place.left += (off / turn).round() * turn;
        }
        self.glide.to(place);
    }

    /// How nearly the glass is over the petal round `angle`, 0 to 1.
    pub(super) fn settled(&self, angle: f32) -> f32 {
        let place = self.glide.place();
        let off = (place.left + place.width / 2.0) / 100.0 - angle;
        let off = off - (off / TAU).round() * TAU;
        (1.0 - off.abs() / NEAR).clamp(0.0, 1.0) * (place.top / 100.0).clamp(0.0, 1.0)
    }

    /// Shape the lens to separate petals round the drop at `glass`, and give the drop to draw with
    /// it: the last one where the lens is a frame behind.
    pub(super) fn float(
        &mut self,
        now: Instant,
        glass: Vec<Point<Pixels>>,
        centre: Point<Pixels>,
        cx: &mut App,
    ) -> Vec<Point<Pixels>> {
        let scale = self.scale();
        let count = self.ring.choices().len();
        let shown = reveal(now.duration_since(self.shown_at).as_secs_f32(), 0, 1);
        let out = shown * ((scale - TO) / (0.95 - TO)).clamp(0.0, 1.0);
        let settled = (0..count)
            .map(|at| self.settled(middle(at, count)))
            .fold(1.0 - self.glide.place().top / 40.0, f32::max)
            .clamp(0.0, 1.0);
        let turn = self.turn * (1.0 - shown);
        let petals = floating(count, turn, out, scale, settled, &glass, centre);
        let drawn = match &self.floating {
            Some(last) if *last == petals => return glass,
            Some(last) if A_FRAME_BEHIND => (last.held.iter())
                .map(|&(x, y)| point(centre.x + px(x), centre.y + px(y)))
                .collect(),
            Some(_) | None => glass,
        };
        self.frame.float_petals(petals.clone(), cx);
        self.floating = Some(petals);
        drawn
    }
}

/// The ring's glass: its petals `out` of the middle (0 to 1), `held` over them at its
/// petal if `settled` (1), running into those it passes until then.
fn floating(
    count: usize,
    turn: f32,
    out: f32,
    scale: f32,
    settled: f32,
    held: &[Point<Pixels>],
    centre: Point<Pixels>,
) -> Floating {
    let between = |from: f32, to: f32| (from + (to - from) * out) * scale;
    Floating {
        count,
        turn,
        band: (between(12.0, INNER), between(HUB - 4.0, OUTER)),
        half_gap: HALF_GAP * scale,
        corner: CORNER * scale,
        middle: HUB * scale,
        joins: JOINS * (1.0 - out),
        held: (held.iter())
            .map(|at| (f32::from(at.x - centre.x), f32::from(at.y - centre.y)))
            .collect(),
        runs: RUNS * (1.0 - settled),
        panes: (0.0, 0.0),
    }
}
