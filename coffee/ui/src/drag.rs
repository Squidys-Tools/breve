//! What a drag of something in breve comes to. Coffee says where the pointer is and no more, so what it has to be compared
//! with is kept here.

use coffee::*;

/// What is pulled along by a drag that moves it, so that the pointer's place in it says nothing.
#[derive(Default)]
pub struct Grab(Option<Point>);

impl Grab {
    /// Where what was `at` a place when the drag began is now.
    pub fn follow(&mut self, e: &Event, at: (f32, f32)) -> (f32, f32) {
        let now = e.window_pos;
        let from = *self.0.get_or_insert(pt(now.x - at.0, now.y - at.1));
        if e.phase == Phase::Ended {
            self.0 = None;
        }
        (now.x - from.x, now.y - from.y)
    }
}

/// A press that becomes a drag once it has gone far enough.
#[derive(Default)]
pub struct Pull(Option<Point>);

impl Pull {
    /// How far it takes.
    const SLOP: f32 = 7.0;

    /// It has gone far enough by now.
    pub fn is_far(&mut self, e: &Event) -> bool {
        let now = e.window_pos;
        let from = match e.phase {
            Phase::Began => *self.0.insert(now),
            _ => self.0.unwrap_or(now),
        };
        (now.x - from.x).hypot(now.y - from.y) >= Self::SLOP
    }
}

/// Whether a drag over something came from outside breve. Coffee tells of its own there too.
pub fn is_from_outside(e: &Event) -> bool {
    !e.paths.is_empty()
}
