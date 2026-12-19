//! What Magnify puts over a display: the screen as it was when it was asked for, held still, and
//! the glass over it where the pointer is, with the pointer itself hidden. The rules, and the
//! drawing of the glass, are in `model::magnify`; every move of the pointer, turn of the wheel or
//! change of look draws it again, and nothing else does. Tab and Shift+Tab, or 1 to 6, change the
//! look; a caption under the glass names it.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    BoxShadow, Context, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    ObjectFit, Pixels, Point, Render, RenderImage, ScrollEvent, Window, div, hsla, img, point,
    prelude::*, px, rgba,
};
use image::{Frame, RgbaImage};

use crate::os;
use model::magnify::{Lens, Screen, Style, render};

/// One wheel notch, as the pixels a smooth wheel reports for it.
const NOTCH: f32 = 20.0;
/// Between the glass and its caption, and the caption's height, in logical pixels.
const CAPTION_GAP: f32 = 10.0;
const CAPTION_HEIGHT: f32 = 24.0;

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
        let side = (lens.diameter() * self.scale).round().max(1.0) as u32;
        let screen = Screen {
            width: self.width,
            height: self.height,
            bgra: &self.pixels,
        };
        let center = (f32::from(at.x) * self.scale, f32::from(at.y) * self.scale);
        let drawn = render(&screen, center, lens.zoom(), lens.style(), side);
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

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let mut lens = self.lens.get();
        let style = match keystroke.key.as_str() {
            "escape" => {
                window.remove_window();
                return;
            }
            "tab" => lens.style().next(!keystroke.modifiers.shift),
            key => match key.parse().ok().and_then(Style::numbered) {
                Some(style) => style,
                None => return,
            },
        };
        if style == lens.style() {
            return;
        }
        lens.set_style(style);
        self.lens.set(lens);
        self.refresh(cx);
    }
}

/// The glass's own shadow, and the light halo around it, where its look has them.
fn shadow(style: Style) -> Vec<BoxShadow> {
    let mut shadows = Vec::new();
    let halo = style.halo();
    if halo > 0.0 {
        shadows.push(BoxShadow {
            color: hsla(0.0, 0.0, 1.0, halo),
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(36.0),
            spread_radius: px(6.0),
            inset: false,
        });
    }
    let depth = style.shadow();
    if depth > 0.0 {
        shadows.push(BoxShadow {
            color: hsla(0.0, 0.0, 0.0, depth),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(28.0),
            spread_radius: px(0.0),
            inset: false,
        });
    }
    shadows
}

/// Which look is on, and how to change it, under the glass, or over it at the bottom of the screen.
fn caption(style: Style, at: Point<Pixels>, diameter: f32, height: Pixels) -> impl IntoElement {
    let below = at.y + px(diameter / 2.0 + CAPTION_GAP);
    let top = if below + px(CAPTION_HEIGHT) > height {
        at.y - px(diameter / 2.0 + CAPTION_GAP + CAPTION_HEIGHT)
    } else {
        below
    };
    let label = format!(
        "{}  {} of {}  ·  Tab",
        style.name(),
        style.number(),
        Style::count()
    );
    div()
        .absolute()
        .top(top)
        .left(at.x - px(diameter / 2.0))
        .w(px(diameter))
        .flex()
        .justify_center()
        .child(
            div()
                .h(px(CAPTION_HEIGHT))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(rgba(0x000000b3))
                .text_color(rgba(0xffffffe6))
                .text_size(px(12.0))
                .child(label),
        )
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The first frame: the glass where the pointer was when it was asked for.
        if self.glass.is_none() {
            self.refresh(cx);
        }
        let lens = self.lens.get();
        let (diameter, style) = (lens.diameter(), lens.style());
        let height = window.viewport_size().height;
        let glass = self.glass.clone().zip(self.pointer).map(|(glass, at)| {
            div()
                .absolute()
                .left(at.x - px(diameter / 2.0))
                .top(at.y - px(diameter / 2.0))
                .size(px(diameter))
                .rounded_full()
                .shadow(shadow(style))
                .child(img(glass).size_full().object_fit(ObjectFit::Fill))
        });
        let caption = self.pointer.map(|at| caption(style, at, diameter, height));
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
            .children(caption)
    }
}
