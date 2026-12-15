//! The glass behind the notch. Linux has no compositor glass here yet, so [`Backdrop::new`]
//! refuses and the windows fall back to their tint, as Windows 10 falls back to acrylic.

use std::io;

use crate::os::HWND;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Live,
    Host,
}

/// Never made on Linux yet.
pub struct Backdrop;

impl Backdrop {
    pub fn new(_hwnd: HWND, _kind: Kind, _cx: &mut gpui::App) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no compositor glass on Linux yet",
        ))
    }

    pub fn with_lens(self, _hwnd: HWND, _live: bool, _cx: &mut gpui::App) -> Self {
        self
    }

    pub fn with_floating_lens(self, _hwnd: HWND, _reach: (f32, f32), _cx: &mut gpui::App) -> Self {
        self
    }

    pub fn set_lens_active(&self, _active: bool) {}

    pub fn has_lens(&self) -> bool {
        false
    }

    pub fn set_live_lens(&self, _live: bool) {}

    pub fn shape(&self) -> Shape {
        Shape
    }

    pub fn capsule(&self) -> Shape {
        Shape
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Outline {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
}

#[derive(Clone)]
pub struct Shape;

impl Shape {
    pub fn set(
        &self,
        _origin: (i32, i32),
        _size: (i32, i32),
        _scale: f32,
        _outline: Outline,
        _open: bool,
    ) {
    }

    pub fn restack(&self) {}
}
