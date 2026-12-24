//! The page capsule under the notch, and the drop of glass its highlight turns into while it is
//! held: where they are in the window, for its region and its glass.

use crate::backdrop::{Bar, Outline};
use crate::os;

use super::CAPSULE;

/// The window's room under the capsule for the drop, which is taller, and its shadow.
pub(super) const ROOM: f32 = 10.0;

/// A drop of glass over the capsule, in logical pixels: its middle from the capsule's left, its
/// size, and how far it has melted from solid (0) to glass (1).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Held {
    pub centre: f32,
    pub width: f32,
    pub height: f32,
    pub melted: f32,
}

/// The capsule `left` and `top` in its window, in logical pixels.
#[derive(Clone, Copy)]
pub(super) struct Hung {
    pub left: f32,
    pub top: f32,
    pub held: Option<Held>,
}

impl Hung {
    /// Where it takes clicks, and on Windows shows at all: only below the notch, which ends at
    /// `below`, and further out while a drop is held over it.
    pub fn clip(self, below: f32, scale: f32) -> os::Capsule {
        let room = if self.held.is_some() { ROOM } else { 0.0 };
        let px = |v: f32| (v * scale).round() as i32;
        let top = (self.top - room).max(below);
        os::Capsule {
            left: px(self.left - room),
            top: px(top),
            width: px(CAPSULE.0 + 2.0 * room),
            height: px((self.top + CAPSULE.1 + room - top).max(0.0)),
        }
    }

    pub fn glass(self, scale: f32) -> Bar {
        let outline = |x: f32, y: f32, width: f32, height: f32| Outline {
            x: x * scale,
            y: y * scale,
            width: width * scale,
            height: height * scale,
            radius: height * scale / 2.0,
        };
        let drop = self.held.map(|held| {
            let left = self.left + held.centre - held.width / 2.0;
            let top = self.top + (CAPSULE.1 - held.height) / 2.0;
            outline(left, top, held.width, held.height)
        });
        Bar {
            outline: outline(self.left, self.top, CAPSULE.0, CAPSULE.1),
            drop: drop.unwrap_or_default(),
            melted: self.held.map_or(0.0, |held| held.melted),
        }
    }
}
