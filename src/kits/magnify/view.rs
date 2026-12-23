//! What Magnify puts over a display: the screen as it was when it was asked for, held still, and
//! the glass over it where the pointer is, with the pointer itself hidden. The rules, and the
//! drawing of the glass, are in `model::magnify`; every move of the pointer or turn of the wheel
//! draws it again, and nothing else does.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Context, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit,
    Pixels, Point, Render, RenderImage, ScrollEvent, Window, div, img, prelude::*, px, size,
};
use image::{Frame, RgbaImage};

use crate::os;
use model::magnify::{Lens, Screen, margin, render};

/// One wheel notch, as the pixels a smooth wheel reports for it.
const NOTCH: f32 = 20.0;

/// The pointer stays hidden for as long as the glass is up: the glass shows where it is, and the
/// pointer's own crosshair would sit over the middle of what it magnifies.
struct HiddenPointer;

impl HiddenPointer {
    fn new() -> Self {
        os::screen::hide_pointer(true);
        HiddenPointer
    }
}

impl Drop for HiddenPointer {
    fn drop(&mut self) {
        os::screen::hide_pointer(false);
    }
}

pub(super) struct View {
    /// The whole display, as a picture to lay down, and as pixels to draw the glass from.
    picture: Arc<RenderImage>,
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    scale: f32,
    /// Kept in the kit, so the next time starts where this one ended.
    lens: Rc<Cell<Lens>>,
    pointer: Option<Point<Pixels>>,
    glass: Option<Arc<RenderImage>>,
    focus: FocusHandle,
    _hidden: HiddenPointer,
}

impl View {
    pub(super) fn new(
        shot: (u32, u32, Vec<u8>),
        scale: f32,
        start: Point<Pixels>,
        lens: Rc<Cell<Lens>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (width, height, pixels) = shot;
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let picture = RgbaImage::from_raw(width, height, pixels.clone())
            .map(|buffer| Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
            .unwrap_or_else(|| Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(1, 1))])));
        View {
            picture,
            pixels,
            width,
            height,
            scale,
            lens,
            pointer: Some(start),
            glass: None,
            focus,
            _hidden: HiddenPointer::new(),
        }
    }

    /// Draw the glass again, where the pointer is, and let the last one's texture go.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.pointer else {
            return;
        };
        let lens = self.lens.get();
        let (side, full) = self.sides(lens);
        let screen = Screen {
            width: self.width,
            height: self.height,
            bgra: &self.pixels,
        };
        let center = (f32::from(at.x) * self.scale, f32::from(at.y) * self.scale);
        let drawn = render(&screen, center, lens.zoom(), side);
        let Some(buffer) = RgbaImage::from_raw(full, full, drawn) else {
            return;
        };
        let made = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
        if let Some(old) = self.glass.replace(made) {
            crate::icon::forget(vec![old], cx);
        }
        cx.notify();
    }

    /// Across the glass, and across its picture with the glass that spills past it, in physical
    /// pixels.
    fn sides(&self, lens: Lens) -> (u32, u32) {
        let side = (lens.diameter() * self.scale).round().max(1.0) as u32;
        (side, side + 2 * margin(side))
    }

    fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pointer = Some(event.position);
        self.refresh(cx);
    }

    fn scrolled(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let notches = event
            .delta
            .pixel_delta(px(NOTCH), size(px(NOTCH), px(NOTCH)))
            .y
            / px(NOTCH);
        let mut lens = self.lens.get();
        lens.scroll(notches, event.modifiers.control);
        self.lens.set(lens);
        self.refresh(cx);
    }

    fn pressed(&mut self, _: &MouseDownEvent, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, _: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            window.remove_window();
        }
    }
}

impl Render for View {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The first frame: the glass where the pointer was when it was asked for.
        if self.glass.is_none() {
            self.refresh(cx);
        }
        let across = self.sides(self.lens.get()).1 as f32 / self.scale;
        let glass = self.glass.clone().zip(self.pointer).map(|(glass, at)| {
            img(glass)
                .absolute()
                .left(at.x - px(across / 2.0))
                .top(at.y - px(across / 2.0))
                .size(px(across))
                .object_fit(ObjectFit::Fill)
        });
        div()
            .id("magnify")
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::moved))
            .on_scroll(cx.listener(Self::scrolled))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::pressed))
            .child(
                img(self.picture.clone())
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            )
            .children(glass)
    }
}
