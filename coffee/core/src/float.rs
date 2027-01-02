//! What floats over the desktop, wherever it is put: it springs out from a little under its size about its middle, and
//! folds away again.

use model::rise::Body;
use model::spring::{Spring, SpringConfig, stretched};

use crate::transform::Look;

/// Where it springs out from, as a share of its size.
const FROM: f32 = 0.82;

#[derive(Clone, Debug)]
pub struct Float {
    width: Spring,
    height: Spring,
    /// What it is, or is on its way to.
    full: (f32, f32),
    open: bool,
    /// Where its middle is, from the middle of the screen's top edge.
    pub at: (f32, f32),
}

impl Float {
    pub fn new(at: (f32, f32)) -> Self {
        let still = Spring::new(0.0, SpringConfig::ISLAND);
        Self {
            width: still,
            height: still,
            full: (0.0, 0.0),
            open: false,
            at,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// There is something of it to draw.
    pub fn is_seen(&self) -> bool {
        self.open || self.height.value > 1.0
    }

    pub(crate) fn open(&mut self, full: (f32, f32)) {
        if !self.is_seen() {
            self.width = Spring::new(full.0 * FROM, SpringConfig::ISLAND);
            self.height = Spring::new(full.1 * FROM, SpringConfig::ISLAND);
        }
        self.open = true;
        self.grow(full);
    }

    /// Up at once at its full size, for the pointer that already has it.
    pub(crate) fn appear(&mut self, full: (f32, f32)) {
        self.width = Spring::new(full.0, SpringConfig::ISLAND);
        self.height = Spring::new(full.1, SpringConfig::ISLAND);
        (self.full, self.open) = (full, true);
    }

    pub(crate) fn grow(&mut self, full: (f32, f32)) {
        self.full = full;
        self.width.set_target(full.0);
        self.height.set_target(full.1);
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
        self.width.set_target(self.full.0 * FROM);
        self.height.set_target(0.0);
    }

    pub(crate) fn step(&mut self, dt: f32) -> bool {
        let moving = self.width.step(dt) | self.height.step(dt);
        if !self.is_seen() {
            // What is left of its spring would be out of sight.
            self.height = Spring::new(0.0, SpringConfig::ISLAND);
            return false;
        }
        moving
    }

    /// The glass, in the middle of a `stage`.
    pub fn look(&self, stage: (f32, f32)) -> Option<Look> {
        if !self.is_seen() {
            return None;
        }
        let (width, height) = stretched(&self.width, &self.height);
        let height = height.max(0.0);
        let body = Body {
            left: (stage.0 - width) / 2.0,
            top: (stage.1 - height) / 2.0,
            width,
            height,
        };
        let shown = match self.open {
            true => 1.0,
            false => (height / self.full.1.max(1.0)).clamp(0.0, 1.0),
        };
        Some(Look {
            body,
            shown,
            reach: self.full.1,
        })
    }
}
