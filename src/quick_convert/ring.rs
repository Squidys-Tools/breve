//! The ring, after Tangerine's wheel: a disc of glass at the pointer, its petals laid clockwise
//! from the top as `model::ring_menu` orders them, around a hub showing what it acts on. It takes
//! the focus so the arrows, Enter and Escape work, and closes when it loses it. Pointing lights a
//! petal and a click picks it; Convert turns the ring to the formats, and the hub or Escape turns
//! it back. There is at most one.
//!
//! It springs open from the pointer, its petals coming in clockwise; the formats turn in like a
//! dial; a lit petal springs out; a pick or a dismissal folds the disc away. Nothing repaints once
//! it all settles.

use std::path::PathBuf;
use std::time::Instant;

use crate::os::HWND;
use gpui::{
    App, Context, Div, FocusHandle, FontWeight, Glass, Global, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, Size, Subscription, WeakEntity, Window,
    WindowHandle, canvas, div, point, prelude::*, px, rgba,
};

use super::hub::{Hub, Preview, glyph, load, words};
use super::petal::{INNER, OUTER, PUSH, Petal, white};
use crate::frame::{Frame, Popup, Shape, open_window, when_open};
use crate::icons::icon;
use crate::log::LogErr;
use crate::{Island, os, sheen};
use model::float::{Rect, center_under};
use model::ring_menu::{Choice, Click, Pick, REVEAL, Ring, middle, reveal, sector_at};
use model::spring::{Spring, SpringConfig};

/// The disc's diameter, logical pixels: the petals and the room a lit one moves out into.
const SIZE: f32 = 2.0 * (OUTER + PUSH + 8.0);
/// Kept between the disc and the work area's edge.
const MARGIN: f32 = 8.0;
/// The disc opens from this share of its size, and folds toward `TO`; it goes once its contents
/// have faded, before the spring's slow tail.
const FROM: f32 = 0.72;
const TO: f32 = 0.5;
/// A little overshoot opening; none folding, which is quick.
const OPEN: SpringConfig = SpringConfig {
    stiffness: 380.0,
    damping: 24.0,
    mass: 1.0,
};
const FOLD: SpringConfig = SpringConfig {
    stiffness: 1400.0,
    damping: 75.0,
    mass: 1.0,
};
/// A petal lighting: fast, barely bouncing. Its spring runs 0 to 100.
const LIGHT: SpringConfig = SpringConfig {
    stiffness: 700.0,
    damping: 42.0,
    mass: 1.0,
};
/// The drop going round, and swelling: springs of hundredths, of a radian and of itself.
const GLIDE: SpringConfig = SpringConfig {
    stiffness: 420.0,
    damping: 32.0,
    mass: 1.0,
};
/// The drop's diameter: a little more than the petals' band.
const DROP: f32 = OUTER - INNER + 12.0;
/// How far a ring turns as it comes in, radians: the formats from the left, the first ring back
/// from the right.
const TURN: f32 = 0.35;

struct Open(WindowHandle<RingView>);

impl Global for Open {}

pub struct RingView {
    island: WeakEntity<Island>,
    files: Vec<PathBuf>,
    ring: Ring,
    preview: Preview,
    /// The petal under the pointer or the arrows.
    lit: Option<usize>,
    /// The disc's diameter, and how lit each petal is.
    disc: Spring,
    lights: Vec<Spring>,
    /// The drop of glass over the lit petal: the way it points, and how much of it there is.
    drop: (Spring, Spring),
    /// When the petals on show began coming in, and which way they turn as they do.
    shown_at: Instant,
    turn: f32,
    last_frame: Option<Instant>,
    frame: Frame,
    focus: FocusHandle,
    /// The window in front when the shortcut was pressed, which gets the foreground back.
    previous: usize,
    /// Folding away, and then gone.
    closing: bool,
    removing: bool,
    _activation: Option<Subscription>,
}

/// Open the ring for `files` at the pointer, which is in `place` with its display's work area and
/// scale, instead of one already up.
pub(super) fn open(
    cx: &mut App,
    island: WeakEntity<Island>,
    files: Vec<PathBuf>,
    previous: usize,
    (cursor, work, scale): ((i32, i32), Rect, f32),
) {
    if let Some(handle) = cx.try_global::<Open>().map(|open| open.0) {
        handle.update(cx, |ring, _, cx| ring.close(false, cx)).ok();
    }
    let side = (SIZE * scale).round() as i32;
    let margin = (MARGIN * scale).round() as i32;
    let center = center_under(cursor, (side, side), work, margin);
    let opened = open_window(
        cx,
        Popup {
            title: "Breve quick convert",
            origin: (center.0 - side / 2, center.1 - side / 2),
            size: (SIZE, SIZE),
            scale,
            activate: true,
            shape: Shape::Disc,
        },
        move |hwnd, frame, window, cx| {
            if let Some(hwnd) = hwnd {
                os::bring_to_front(hwnd);
            }
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            let activation =
                cx.observe_window_activation(window, |ring: &mut RingView, window, cx| {
                    if !window.is_window_active() {
                        ring.close(false, cx);
                    }
                });
            let previews = load(files.clone(), (96.0 * scale).round() as i32);
            cx.spawn(async move |ring, cx| {
                if let Ok(preview) = previews.recv().await {
                    ring.update(cx, |ring, cx| {
                        ring.preview = preview;
                        cx.notify();
                    })
                    .ok();
                }
            })
            .detach();
            let ring = Ring::new(&files);
            let mut disc = Spring::new(SIZE * FROM, OPEN);
            disc.set_target(SIZE);
            RingView {
                island,
                lights: lights(&ring),
                drop: (Spring::new(0.0, GLIDE), Spring::new(0.0, GLIDE)),
                ring,
                files,
                preview: Preview::default(),
                lit: None,
                disc,
                shown_at: Instant::now(),
                turn: 0.0,
                last_frame: None,
                frame,
                focus,
                previous,
                closing: false,
                removing: false,
                _activation: Some(activation),
            }
        },
    );
    when_open(cx, opened, |opened, cx| match opened {
        Ok(handle) => cx.set_global(Open(handle)),
        Err(err) => eprintln!("breve: could not open Quick convert's ring: {err}"),
    });
}

fn lights(ring: &Ring) -> Vec<Spring> {
    (ring.choices().iter())
        .map(|_| Spring::new(0.0, LIGHT))
        .collect()
}

impl RingView {
    /// Fold the disc away; the window goes once it has. With `give_back`, the window that was
    /// in front gets the foreground back at once.
    fn close(&mut self, give_back: bool, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        self._activation = None;
        if give_back {
            os::restore_foreground(HWND(self.previous as *mut _));
        }
        self.disc = Spring::new(self.disc.value, FOLD);
        self.disc.set_target(SIZE * TO);
        self.last_frame = None;
        cx.notify();
    }

    fn is_first(&self) -> bool {
        self.ring == Ring::new(&self.files)
    }

    /// Put `ring` on show, its petals turning in from `turn`.
    fn show(&mut self, ring: Ring, turn: f32, cx: &mut Context<Self>) {
        self.lights = lights(&ring);
        self.ring = ring;
        self.lit = None;
        self.send_drop();
        self.shown_at = Instant::now();
        self.turn = turn;
        cx.notify();
    }

    fn back_or_close(&mut self, cx: &mut Context<Self>) {
        if self.is_first() {
            return self.close(true, cx);
        }
        self.show(Ring::new(&self.files), TURN, cx);
    }

    fn choose(&mut self, sector: usize, cx: &mut Context<Self>) {
        let mut ring = self.ring.clone();
        match ring.click(sector) {
            Click::Miss => {}
            Click::Opened => self.show(ring, -TURN, cx),
            Click::Picked(pick) => self.pick(pick, cx),
        }
    }

    fn pick(&mut self, pick: Pick, cx: &mut Context<Self>) {
        let (island, files) = (self.island.clone(), self.files.clone());
        self.close(true, cx);
        // Out of this window's update: a run opens windows of its own.
        cx.defer(move |cx| {
            if let Some(island) = island.upgrade() {
                super::run(cx, &island, files, pick);
            }
        });
    }

    /// The disc's scale this frame: its diameter over its full size.
    fn scale(&self) -> f32 {
        (self.disc.value / SIZE).max(0.0)
    }

    /// The petal a point in the window is over.
    fn hit(&self, position: Point<Pixels>, viewport: Size<Pixels>) -> Option<usize> {
        let scale = self.scale().max(0.1);
        let offset = (
            (f32::from(position.x) - f32::from(viewport.width) / 2.0) / scale,
            (f32::from(position.y) - f32::from(viewport.height) / 2.0) / scale,
        );
        let count = self.ring.choices().len();
        sector_at(offset, count, (INNER, OUTER + PUSH))
    }

    fn light(&mut self, lit: Option<usize>, cx: &mut Context<Self>) {
        if lit == self.lit {
            return;
        }
        self.lit = lit;
        self.send_drop();
        for (at, light) in self.lights.iter_mut().enumerate() {
            light.set_target(if Some(at) == lit { 100.0 } else { 0.0 });
        }
        cx.notify();
    }

    /// Send the drop the short way round to the lit petal, or let it shrink away where it is.
    fn send_drop(&mut self) {
        let (angle, size) = &mut self.drop;
        let Some(lit) = self.lit else {
            size.set_target(0.0);
            return;
        };
        let to = middle(lit, self.ring.choices().len()) * 100.0;
        let turn = std::f32::consts::TAU * 100.0;
        let round = ((angle.value - to) / turn).round() * turn;
        angle.set_target(to + round);
        if size.value < 5.0 {
            angle.value = angle.target;
            angle.velocity = 0.0;
        }
        size.set_target(100.0);
    }

    fn drop(&self, centre: Point<Pixels>) -> Option<Div> {
        let (angle, size) = &self.drop;
        let side = DROP * self.scale() * size.value / 100.0;
        if side < 2.0 {
            return None;
        }
        let out = ((INNER + OUTER) / 2.0 + PUSH) * self.scale();
        let at = super::petal::along(centre, out, angle.value / 100.0);
        let glass =
            (Glass::default().tint(rgba(sheen::LENS))).opacity((size.value / 40.0).clamp(0.0, 1.0));
        Some(
            (div().absolute().left(at.x - px(side / 2.0)))
                .top(at.y - px(side / 2.0))
                .size(px(side))
                .opacity(fade(self.scale()))
                .child(glass),
        )
    }

    fn on_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        let lit = self.hit(event.position, window.viewport_size());
        self.light(lit, cx);
    }

    fn on_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        match self.hit(event.position, window.viewport_size()) {
            Some(sector) => self.choose(sector, cx),
            None => self.back_or_close(cx),
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let count = self.ring.choices().len();
        if count == 0 || self.closing {
            return;
        }
        let step = |by: usize| match self.lit {
            Some(at) => (at + by) % count,
            None if by == 1 => 0,
            None => count - 1,
        };
        let lit = match event.keystroke.key.as_str() {
            "escape" | "backspace" => return self.back_or_close(cx),
            "enter" | "space" => {
                if let Some(at) = self.lit {
                    self.choose(at, cx);
                }
                return;
            }
            "right" | "down" | "tab" => step(1),
            "left" | "up" => step(count - 1),
            _ => return,
        };
        cx.stop_propagation();
        self.light(Some(lit), cx);
    }

    /// Step the springs, asking for another frame while anything moves. Once the disc has
    /// folded, the window goes, from outside this draw.
    fn step(&mut self, now: Instant, window: &mut Window, cx: &mut Context<Self>) {
        let dt = (self.last_frame).map_or(1.0 / 120.0, |t| now.duration_since(t).as_secs_f32());
        let folded = self.closing && fade(self.scale()) <= 0.0;
        let mut moving = !folded && self.disc.step(dt);
        for light in &mut self.lights {
            moving |= light.step(dt);
        }
        moving |= self.drop.0.step(dt) | self.drop.1.step(dt);
        moving |= !self.closing && now.duration_since(self.shown_at).as_secs_f32() < REVEAL;
        self.last_frame = moving.then_some(now);
        if moving {
            window.request_animation_frame();
        } else if self.closing && !self.removing {
            self.removing = true;
            cx.spawn_in(window, async move |_, cx| {
                cx.update(|window, _| window.remove_window()).log_err();
            })
            .detach();
        }
    }

    /// Each petal as drawn this frame.
    fn petals(&self, now: Instant) -> Vec<(Choice, Petal)> {
        let count = self.ring.choices().len();
        let elapsed = now.duration_since(self.shown_at).as_secs_f32();
        let width = std::f32::consts::TAU / count.max(1) as f32;
        let disc = self.scale();
        (self.ring.choices().iter().copied().enumerate())
            .map(|(at, choice)| {
                let shown = reveal(elapsed, at, count);
                let lit = self.lights.get(at).map_or(0.0, |light| light.value / 100.0);
                let petal = Petal {
                    middle: middle(at, count) + self.turn * (1.0 - shown),
                    width,
                    scale: disc * (0.86 + 0.14 * shown),
                    lit,
                    shown: shown * fade(disc),
                };
                (choice, petal)
            })
            .collect()
    }

    fn label(choice: Choice, petal: &Petal, centre: Point<Pixels>) -> impl IntoElement + use<> {
        let at = super::petal::along(
            petal.centre(centre),
            (INNER + OUTER) / 2.0 * petal.scale,
            petal.middle,
        );
        let (name, second) = words(choice);
        let colour = white(petal.shown);
        let (width, height) = (76.0, 46.0);
        div()
            .absolute()
            .left(at.x - px(width / 2.0))
            .top(at.y - px(height / 2.0))
            .w(px(width))
            .h(px(height))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(3.0))
            .text_color(colour)
            .children(glyph(choice).map(|glyph| icon(glyph, 18.0, colour)))
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(14.0))
                    .font_weight(FontWeight::BOLD)
                    .whitespace_nowrap()
                    .child(name.to_uppercase()),
            )
            .children(second.map(|second| {
                div()
                    .text_size(px(9.0))
                    .line_height(px(10.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(white(petal.shown * 0.62))
                    .whitespace_nowrap()
                    .child(second)
            }))
    }
}

/// How visible the disc's contents are at `scale`: whole when open, gone as it folds.
fn fade(scale: f32) -> f32 {
    ((scale - TO - 0.1) / 0.3).clamp(0.0, 1.0)
}

impl Render for RingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.step(now, window, cx);
        let side = self.disc.value.max(1.0);
        self.frame
            .sync(side, side, 0.0, window.scale_factor(), false, cx);
        let viewport = window.viewport_size();
        let centre = point(viewport.width / 2.0, viewport.height / 2.0);
        let petals = self.petals(now);
        let labels: Vec<_> = (petals.iter())
            .map(|(choice, petal)| Self::label(*choice, petal, centre).into_any_element())
            .collect();
        let hub = Hub {
            count: self.files.len(),
            preview: &self.preview,
            scale: self.scale(),
            shown: fade(self.scale()),
        }
        .render((f32::from(centre.x), f32::from(centre.y)));
        let shapes: Vec<Petal> = petals.into_iter().map(|(_, petal)| petal).collect();
        let bands = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                for petal in &shapes {
                    petal.paint(bounds.center(), window);
                }
            },
        )
        .absolute()
        .size_full();
        let content = div()
            .relative()
            .size_full()
            .child(bands)
            .children(labels)
            .children(self.drop(centre))
            .child(hub)
            .into_any_element();
        div()
            .id("quick-convert")
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_move(cx.listener(Self::on_move))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_down))
            .children(self.frame.draw(viewport, side, content, None))
    }
}
