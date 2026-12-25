//! What Magnify puts over a display: the screen as it was when it was asked for, held still, and a
//! drop of glass over it where the pointer is, with the pointer itself hidden. It swells out of the
//! pointer and shrinks back into it, eases to a new zoom or size, and stretches a little as it is
//! thrown (`model::magnify`). GPUI's glass does the magnifying; nothing repaints while it rests.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FocusHandle, Glass, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ObjectFit, Pixels, Point, Render, RenderImage, ScrollEvent, Window, div, img,
    point, prelude::*, px, size,
};
use image::{Frame, RgbaImage};

use super::soft::Soft;
use crate::log::LogErr;
use crate::{config, os};
use model::magnify::{Lens, outline};
use model::spring::{Spring, SpringConfig};

/// One wheel notch, as the pixels a smooth wheel reports for it.
const NOTCH: f32 = 20.0;
/// How far in the edge bends, as a share of the glass across: the middle past it is even.
const BEND: f32 = 0.17;
/// The glass opens from this share of its size.
const FROM: f32 = 0.35;

/// Springs run in hundredths. A little overshoot opening; none closing.
const OPEN: SpringConfig = SpringConfig {
    stiffness: 420.0,
    damping: 28.0,
    mass: 1.0,
};
const CLOSE: SpringConfig = SpringConfig {
    stiffness: 1400.0,
    damping: 75.0,
    mass: 1.0,
};
/// The zoom and the size easing to where the wheel put them.
const EASE: SpringConfig = SpringConfig {
    stiffness: 600.0,
    damping: 46.0,
    mass: 1.0,
};
/// What trails behind the glass, whose lag stretches it: a wobble as it stops.
const TRAIL: SpringConfig = SpringConfig {
    stiffness: 380.0,
    damping: 22.0,
    mass: 1.0,
};
const FULL: f32 = 100.0;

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
    /// The whole display, laid down under the glass.
    picture: Arc<RenderImage>,
    soft: Option<Soft>,
    /// Kept in the kit, so the next time starts where this one ended.
    lens: Rc<Cell<Lens>>,
    pointer: Point<Pixels>,
    /// How far open it is, its zoom, its size, and where what trails behind it is.
    open: Spring,
    zoom: Spring,
    diameter: Spring,
    trail: [Spring; 2],
    last_frame: Option<Instant>,
    closing: bool,
    focus: FocusHandle,
    _hidden: HiddenPointer,
}

impl View {
    pub(super) fn new(
        shot: (u32, u32, Vec<u8>),
        start: Point<Pixels>,
        lens: Rc<Cell<Lens>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (width, height, pixels) = shot;
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let soft = config::get().soft_magnifier.then(|| Soft {
            width,
            height,
            pixels: pixels.clone(),
            drawn: None,
        });
        let picture = RgbaImage::from_raw(width, height, pixels)
            .map(|buffer| Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
            .unwrap_or_else(|| Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(1, 1))])));
        let mut open = Spring::new(0.0, OPEN);
        open.set_target(FULL);
        View {
            picture,
            soft,
            pointer: start,
            open,
            zoom: Spring::new(lens.get().zoom() * FULL, EASE),
            diameter: Spring::new(lens.get().diameter(), EASE),
            trail: [start.x, start.y].map(|at| Spring::new(f32::from(at), TRAIL)),
            lens,
            last_frame: None,
            closing: false,
            focus,
            _hidden: HiddenPointer::new(),
        }
    }

    /// Shrink the glass into the pointer; the window goes once it has.
    pub(super) fn close(&mut self, cx: &mut Context<Self>) {
        self.closing = true;
        self.open.set_config(CLOSE);
        self.open.set_target(0.0);
        cx.notify();
    }

    fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.pointer = event.position;
        self.trail[0].set_target(f32::from(event.position.x));
        self.trail[1].set_target(f32::from(event.position.y));
        cx.notify();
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
        self.zoom.set_target(lens.zoom() * FULL);
        self.diameter.set_target(lens.diameter());
        cx.notify();
    }

    fn pressed(&mut self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.close(cx);
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            self.close(cx);
        }
    }

    /// Step the springs, asking for another frame while any moves. Once it has closed, the window
    /// goes, from outside this draw.
    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = self.last_frame.map_or(1.0 / 120.0, |then| {
            now.duration_since(then).as_secs_f32() / config::get().slow_motion
        });
        let mut moving = self.open.step(dt) | self.zoom.step(dt) | self.diameter.step(dt);
        for trail in &mut self.trail {
            moving |= trail.step(dt);
        }
        self.last_frame = moving.then_some(now);
        if self.closing && self.open.value < 1.0 {
            cx.spawn_in(window, async move |_, cx| {
                cx.update(|window, _| window.remove_window()).log_err();
            })
            .detach();
        } else if moving {
            window.request_animation_frame();
        }
    }

    fn glass(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let share = (self.open.value / FULL).max(0.0);
        let across = self.diameter.value * (FROM + (1.0 - FROM) * share);
        let zoom = 1.0 + (self.zoom.value / FULL - 1.0) * share;
        let shown = (share * 2.5).min(1.0);
        let at = self.pointer;
        if let Some(soft) = &mut self.soft {
            let glass = soft.glass(at, across, zoom, window.scale_factor(), cx)?;
            return Some(glass.opacity(shown).into_any_element());
        }
        let lag = (
            f32::from(at.x) - self.trail[0].value,
            f32::from(at.y) - self.trail[1].value,
        );
        let outline =
            (outline(across, lag).into_iter()).map(move |(x, y)| point(at.x + px(x), at.y + px(y)));
        let glass = Glass::default()
            .outline(outline)
            .corner_radius(px(across * BEND))
            .magnify(zoom)
            .opacity(shown);
        Some(glass.into_any_element())
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.step(window, cx);
        let glass = self.glass(window, cx);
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
