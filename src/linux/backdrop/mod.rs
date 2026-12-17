//! The glass behind the notch on Linux: the lens alone (docs/internals/linux.md). No compositor
//! here gives a client its blur, so only the island gets a [`Backdrop`], for its open notch's
//! lens; elsewhere [`Backdrop::new`] refuses and the window keeps its tint, as Windows 10 falls
//! back to acrylic. Where the *Glass style* asks, the lens bends behind the page capsule too.

mod lens;
mod subsurface;

use std::io;

use self::lens::Lens;
use crate::look;
use crate::os::{self, HWND};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Live,
    Host,
}

pub struct Backdrop {
    lens: Lens,
}

impl Backdrop {
    /// The island's lens, made now so a failure falls back to the tint at once.
    pub fn new(hwnd: HWND, _kind: Kind, _cx: &mut gpui::App) -> io::Result<Self> {
        if !os::is_island(hwnd) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "no compositor glass on Linux",
            ));
        }
        Ok(Self {
            lens: Lens::new(hwnd)?,
        })
    }

    pub fn with_lens(self, _hwnd: HWND, _live: bool, _cx: &mut gpui::App) -> Self {
        self
    }

    pub fn with_floating_lens(
        self,
        _hwnd: HWND,
        _reach: (f32, f32),
        _live: bool,
        _cx: &mut gpui::App,
    ) -> Self {
        self
    }

    pub fn set_lens_active(&self, _active: bool) {}

    pub fn has_lens(&self) -> bool {
        true
    }

    /// The lens reads the screen once as the notch opens; it can't follow it yet.
    pub fn set_live_lens(&self, _live: bool) {}

    /// Glass is behind the page capsule only while the lens is and the style bends it there.
    pub fn glazes_capsule(&self, lensed: bool) -> bool {
        lensed && look::recipe().capsule.lens
    }

    pub fn shape(&self) -> Shape {
        Shape {
            lens: Some(self.lens.clone()),
        }
    }

    /// The capsule has no glass of its own: [`Shape::bend_capsule`] puts it in the notch's lens.
    pub fn capsule(&self) -> Shape {
        Shape { lens: None }
    }
}

/// A rounded rectangle in physical pixels of the window. Parts outside the window are cut off.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Outline {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
}

#[derive(Clone)]
pub struct Shape {
    lens: Option<Lens>,
}

impl Shape {
    /// The page capsule's glass, in the window as `set`'s outline is: the lens bends behind it too
    /// from its next drawing on, where the style asks. Set before `set`, so one frame draws both.
    pub fn bend_capsule(&self, outline: Outline) {
        if let Some(lens) = &self.lens {
            let glass = outline.height > 0.0 && look::recipe().capsule.lens;
            lens.set_capsule(glass.then_some(outline));
        }
    }

    /// Shape the glass of a window of `size` (physical pixels) on a monitor of `scale`. Only the
    /// open notch has any: the lens.
    pub fn set(
        &self,
        _origin: (i32, i32),
        size: (i32, i32),
        scale: f32,
        outline: Outline,
        open: bool,
    ) {
        let Some(lens) = &self.lens else {
            return;
        };
        if !(open && outline.height > 0.0 && lens.show(size, scale, outline)) {
            lens.hide();
        }
    }

    /// The subsurface stays under the island by itself.
    pub fn restack(&self) {}
}
