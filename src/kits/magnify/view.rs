//! What Magnify puts over a display: the screen as it was when it was asked for, held still, and
//! the glass over it where the pointer is. The rules, and the drawing of the glass, are in
//! `model::magnify`; every move of the pointer or turn of the wheel draws it again, and nothing
//! else does.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Context, CursorStyle, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    ObjectFit, Pixels, Point, Render, RenderImage, ScrollEvent, Window, div, img, prelude::*, px,
};
use image::{Frame, RgbaImage};

use model::magnify::{Lens, Screen, render};

/// One wheel notch, as the pixels a smooth wheel reports for it.
const NOTCH: f32 = 20.0;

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
}

impl View {
    pub(super) fn new(
        shot: (u32, u32, Vec<u8>),
        scale: f32,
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
            pointer: None,
            glass: None,
            focus,
        }
    }

    /// Draw the glass again, where the pointer is, and let the last one's texture go.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.pointer else {
            return;
        };
        let lens = self.lens.get();
        let side = (lens.diameter() * self.scale).round().max(1.0) as u32;
        let screen = Screen {
            width: self.width,
            height: self.height,
            bgra: &self.pixels,
        };
        let center = (f32::from(at.x) * self.scale, f32::from(at.y) * self.scale);
        let drawn = render(&screen, center, lens.zoom(), side);
        let Some(buffer) = RgbaImage::from_raw(side, side, drawn) else {
            return;
        };
        let made = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
        if let Some(old) = self.glass.replace(made) {
            crate::icon::forget(vec![old], cx);
        }
        cx.notify();
    }

    fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pointer = Some(event.position);
        self.refresh(cx);
    }

    fn scrolled(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let notches = event.delta.pixel_delta(px(NOTCH)).y / px(NOTCH);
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The first frame: the glass under a pointer that hasn't moved yet.
        if self.pointer.is_none() {
            self.pointer = Some(window.mouse_position());
            self.refresh(cx);
        }
        let diameter = self.lens.get().diameter();
        let glass = self.glass.clone().zip(self.pointer).map(|(glass, at)| {
            div()
                .absolute()
                .left(at.x - px(diameter / 2.0))
                .top(at.y - px(diameter / 2.0))
                .size(px(diameter))
                .child(img(glass).size_full().object_fit(ObjectFit::Fill))
        });
        div()
            .id("magnify")
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .cursor(CursorStyle::Crosshair)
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
