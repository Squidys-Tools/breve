//! The ring, after Tangerine's wheel: a disc of glass at the pointer, its petals laid clockwise
//! from the top as `model::ring_menu` orders them, around a hub showing what it acts on. It takes
//! the focus so the arrows, Enter and Escape work, and closes when it loses it. Pointing lights a
//! petal and a click picks it; Convert turns the ring to the formats, and the hub or Escape turns
//! it back. There is at most one.
//!
//! It springs open from the pointer, its petals coming in clockwise; the formats turn in like a
//! dial; a pick or a dismissal folds the disc away. A petal of clear glass goes round to what is
//! pointed at, its leading side ahead of the other. Pressed, it swells and can be slid to another
//! petal; letting go picks. Nothing repaints once it all settles.

use std::f32::consts::TAU;
use std::path::PathBuf;
use std::time::Instant;

use crate::os::HWND;
use gpui::{
    App, Context, FocusHandle, Glass, Global, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Size, Subscription, WeakEntity, Window,
    WindowHandle, canvas, div, point, prelude::*, px,
};

use super::hub::{Hub, Preview, load};
use super::petal::{INNER, OUTER, along, corners, fill, label, petal};
use crate::frame::{Frame, Popup, Shape, open_window, when_open};
use crate::log::LogErr;
use crate::{Island, os};
use model::float::{Rect, center_under};
use model::glide::{Glide, Place};
use model::ring_menu::{Choice, Click, Pick, REVEAL, Ring, Wedge, middle, reveal, sector_at};
use model::spring::{Spring, SpringConfig};

/// The disc's diameter, logical pixels: the petals and an even edge round them.
const SIZE: f32 = 2.0 * (OUTER + 8.0);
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
/// The glass petal showing and swelling: quick, not bouncing. These springs run 0 to 100.
const FADE: SpringConfig = SpringConfig {
    stiffness: 700.0,
    damping: 50.0,
    mass: 1.0,
};
/// How far the glass reaches past its petal, and how much further pressed, logical pixels.
const REACH: f32 = 1.5;
const SWELL: f32 = 3.5;
/// How far in the glass bends.
const BEND: f32 = 15.0;
/// How near the glass comes to a petal, radians, before the petal's words show over it.
const NEAR: f32 = 0.16;
/// Petals' fill, and what the glass adds under itself.
const REST: f32 = 0.07;
const FACE: f32 = 0.17;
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
    /// Whether the pointer is down on it.
    pressed: bool,
    /// The disc's diameter.
    disc: Spring,
    /// The glass petal: its sides' angles in hundredths of a radian (none before it was first
    /// anywhere), how much of it shows, and how pressed it is.
    glide: Option<Glide>,
    glass: Spring,
    press: Spring,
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
            let previews = load(files.clone(), (160.0 * scale).round() as i32);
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
                pressed: false,
                glide: None,
                glass: Spring::new(0.0, FADE),
                press: Spring::new(0.0, FADE),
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
        self.ring = ring;
        self.lit = None;
        self.glass = Spring::new(0.0, FADE);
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
        sector_at(offset, count, (INNER, OUTER + 8.0))
    }

    fn light(&mut self, lit: Option<usize>, cx: &mut Context<Self>) {
        if lit == self.lit {
            return;
        }
        self.lit = lit;
        if let Some(lit) = lit {
            self.send_glass(lit);
        }
        self.glass
            .set_target(if lit.is_some() { 100.0 } else { 0.0 });
        cx.notify();
    }

    /// Send the glass the short way round to petal `at`.
    fn send_glass(&mut self, at: usize) {
        let count = self.ring.choices().len().max(1);
        let turn = TAU * 100.0;
        let width = turn / count as f32;
        let mut place = Place {
            left: middle(at, count) * 100.0 - width / 2.0,
            top: 0.0,
            width,
            height: 0.0,
        };
        match &mut self.glide {
            Some(glide) if self.glass.value > 5.0 => {
                let now = glide.place();
                let off = now.left + now.width / 2.0 - (place.left + width / 2.0);
                place.left += (off / turn).round() * turn;
                glide.to(place);
            }
            Some(_) | None => self.glide = Some(Glide::new(place)),
        }
    }

    /// The glass petal this frame.
    fn glass(&self) -> Option<Wedge> {
        let place = self.glide.as_ref()?.place();
        let sides = (place.left / 100.0, (place.left + place.width) / 100.0);
        let reach = REACH + SWELL * self.press.value / 100.0;
        (self.glass.value > 0.0).then(|| petal(sides, self.scale()).grown(reach * self.scale()))
    }

    /// How nearly the glass is over the petal round `angle`, 0 to 1.
    fn settled(&self, angle: f32) -> f32 {
        let Some(place) = self.glide.as_ref().map(Glide::place) else {
            return 0.0;
        };
        let off = (place.left + place.width / 2.0) / 100.0 - angle;
        let off = off - (off / TAU).round() * TAU;
        (1.0 - off.abs() / NEAR).clamp(0.0, 1.0) * self.shows()
    }

    fn shows(&self) -> f32 {
        (self.glass.value / 100.0).clamp(0.0, 1.0) * fade(self.scale())
    }

    fn press(&mut self, pressed: bool, cx: &mut Context<Self>) {
        self.pressed = pressed;
        self.press.set_target(if pressed { 100.0 } else { 0.0 });
        cx.notify();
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
            Some(sector) => {
                self.light(Some(sector), cx);
                self.press(true, cx);
            }
            None => self.back_or_close(cx),
        }
    }

    fn on_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing || !self.pressed {
            return;
        }
        self.press(false, cx);
        if let Some(sector) = self.hit(event.position, window.viewport_size()) {
            self.choose(sector, cx);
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
        moving |= self.glass.step(dt) | self.press.step(dt);
        moving |= self.glide.as_mut().is_some_and(|glide| glide.step(dt));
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

    /// Each petal as drawn this frame: its shape, its middle, and how far in it is.
    fn petals(&self, now: Instant) -> Vec<(Choice, Wedge, f32, f32)> {
        let count = self.ring.choices().len();
        let elapsed = now.duration_since(self.shown_at).as_secs_f32();
        let half = TAU / count.max(1) as f32 / 2.0;
        let disc = self.scale();
        (self.ring.choices().iter().copied().enumerate())
            .map(|(at, choice)| {
                let shown = reveal(elapsed, at, count);
                let middle = middle(at, count) + self.turn * (1.0 - shown);
                let scale = disc * (0.86 + 0.14 * shown);
                let wedge = petal((middle - half, middle + half), scale);
                (choice, wedge, middle, shown * fade(disc))
            })
            .collect()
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
            .sync(side, side, 0.0, window.scale_factor(), true, cx);
        let viewport = window.viewport_size();
        let centre = point(viewport.width / 2.0, viewport.height / 2.0);
        let petals = self.petals(now);
        // What the glass has settled on shows its words over it, clear of its bent rim; what it goes
        // across is under it.
        let (mut under, mut over) = (Vec::new(), Vec::new());
        for &(choice, wedge, middle, shown) in &petals {
            let at = along(centre, (wedge.inner + wedge.outer) / 2.0, middle);
            let settled = self.settled(middle);
            if settled < 1.0 {
                under.push(label(choice, at, shown * (1.0 - settled)));
            }
            if settled > 0.0 {
                over.push(label(choice, at, shown * settled));
            }
        }
        let (glass, shows) = (self.glass(), self.shows());
        let hub = Hub {
            count: self.files.len(),
            preview: &self.preview,
            scale: self.scale(),
            shown: fade(self.scale()),
        }
        .render((f32::from(centre.x), f32::from(centre.y)));
        let fills = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let centre = bounds.center();
                for (_, wedge, _, shown) in petals {
                    fill(wedge, centre, REST * shown, window);
                }
                if let Some(glass) = glass {
                    fill(glass, centre, FACE * shows, window);
                }
            },
        )
        .absolute()
        .size_full();
        let lens = glass.map(|glass| {
            let glass = Glass::default().outline(corners(glass, centre));
            glass.corner_radius(px(BEND)).opacity(shows)
        });
        let content = div()
            .relative()
            .size_full()
            .child(fills)
            .children(under)
            .children(lens)
            .children(over)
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
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_up))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|ring, _, _, cx| ring.press(false, cx)),
            )
            .children(self.frame.draw(viewport, side, content, None))
    }
}
