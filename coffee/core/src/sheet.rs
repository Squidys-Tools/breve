//! A palette's way in and out: it springs out of the top edge at its full width, and leaves the way the
//! notch does, whole, sliding back up through it.

use model::slide::{self, Slide};
use model::spring::{Spring, SpringConfig};

pub struct Sheet {
    full: f32,
    height: Spring,
    leaving: Option<Slide>,
    open: bool,
}

/// The sheet as it is drawn this frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spread {
    pub height: f32,
    /// How far up through the edge it has slid.
    pub lift: f32,
    /// How much of what it holds shows, 0 to 1.
    pub shown: f32,
}

impl Sheet {
    pub fn new(full: f32) -> Self {
        Self {
            full,
            height: Spring::new(0.0, SpringConfig::ISLAND),
            leaving: None,
            open: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Open, or still on its way out.
    pub fn is_seen(&self) -> bool {
        self.open || self.leaving.is_some()
    }

    pub(crate) fn open(&mut self) {
        self.open = true;
        if let Some(slide) = &mut self.leaving {
            slide.come_back();
        }
        self.height.set_target(self.full);
    }

    pub(crate) fn close(&mut self) {
        if !std::mem::take(&mut self.open) {
            return;
        }
        let height = self.height.value;
        let seconds = slide::duration(height);
        match &mut self.leaving {
            Some(slide) => slide.leave_again(height, seconds),
            none => *none = Some(Slide::leaving(height, seconds)),
        }
        self.height.set_target(height);
    }

    /// Whether it is still moving.
    pub(crate) fn tick(&mut self, dt: f32) -> bool {
        let sized = self.height.step(dt);
        let Some(slide) = &mut self.leaving else {
            return sized;
        };
        let sliding = slide.step(dt);
        if slide.is_returning() {
            if !sliding {
                self.leaving = None;
            }
            return sized || sliding;
        }
        if slide.is_gone(self.height.value) {
            self.leaving = None;
            self.height = Spring::new(0.0, SpringConfig::ISLAND);
            return false;
        }
        true
    }

    pub fn spread(&self) -> Spread {
        let (stretch, lift) =
            (self.leaving.as_ref()).map_or((0.0, 0.0), |s| (s.stretch(), s.lift()));
        let height = self.height.value.max(0.0);
        Spread {
            height: height + stretch,
            lift,
            shown: (height / self.full).clamp(0.0, 1.0),
        }
    }
}
