//! A veil over one display while the key is held: the ring, on the display the pointer is on, and
//! the pane of glass where the window would go. All of it springs, and nothing repaints once it
//! has settled. The veil closes itself once the hold is over and both have faded.

mod clear;

use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, Pixels,
    Point, Render, Rgba, Subscription, Window, canvas, div, img, point, prelude::*, px, rgba,
};

use super::liquid::Liquid;
use super::paint::{self, Light, RADIUS, faded};
use super::{Hold, ICON};
use crate::backdrop::{Backdrop, Bar, Outline};
use crate::frame::Glass;
use crate::log::LogErr;
use crate::os;
use crate::veil::Display;
use crate::{config, log, look};
use model::arrange::{Edges, Slot, middle, turned_to};
use model::float::Rect;
use model::petal::Floating;
use model::spring::{Spring, SpringConfig};

/// Left between the pane and the edges of the place it stands for, logical pixels; its corners;
/// and its border.
const INSET: f32 = 8.0;
const CORNER: f32 = 14.0;
const BORDER: f32 = 3.0;
/// Kept between the ring and the display's edge.
const MARGIN: f32 = 10.0;
/// The ring opens from this share of its size.
const FROM: f32 = 0.7;
/// The fills over the glass, and where there is no glass.
const RING: u32 = 0x0000008c;
const RING_BARE: u32 = 0x000000d0;
const PANE: u32 = 0x00000038;
/// The accent in the pane where there is no glass.
const WASH: f32 = 0.22;
const EDGE: u32 = 0xffffff24;

/// A little overshoot opening; none leaving. Springs run 0 to 100, and the light's in degrees.
const OPEN: SpringConfig = SpringConfig {
    stiffness: 520.0,
    damping: 30.0,
    mass: 1.0,
};
const LEAVE: SpringConfig = SpringConfig {
    stiffness: 1600.0,
    damping: 80.0,
    mass: 1.0,
};
const TURN: SpringConfig = SpringConfig {
    stiffness: 620.0,
    damping: 40.0,
    mass: 1.0,
};
const FULL: f32 = 100.0;

pub(super) struct View {
    hold: Entity<Hold>,
    /// The display, and its place among the hold's.
    at: usize,
    area: Rect,
    scale: f32,
    /// The middle of the ring, logical pixels of the display. Drawn there, or as near as leaves it
    /// whole; the pointer is measured from there whatever is drawn.
    pointer: (f32, f32),
    backdrop: Option<Backdrop>,
    /// The panes of glass as last set, to leave them alone while nothing moves.
    glazed: Option<[Outline; 2]>,
    /// The ring in clear glass, and its drop as this frame draws it.
    liquid: Option<Liquid>,
    drop: Vec<(f32, f32)>,
    floated: Option<Floating>,
    /// Where the pane's glass is on screen, in physical pixels.
    washed: Outline,
    ring: Spring,
    light: Spring,
    turn: Spring,
    spread: Spring,
    pane: Spring,
    /// None until a place on this display is first picked.
    edges: Option<Edges>,
    last_frame: Option<Instant>,
    closing: bool,
    _changes: Subscription,
}

impl View {
    pub(super) fn new(
        hold: Entity<Hold>,
        at: usize,
        (_, area, scale): Display,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hwnd = os::hwnd_of(window);
        let glass = config::get().glass.unwrap_or(Glass::Blur);
        let backdrop = hwnd
            .zip(glass.backdrop())
            .filter(|_| !look::is_black())
            .and_then(|(hwnd, kind)| {
                Backdrop::new(hwnd, kind, Some((area, scale)), cx)
                    .map_err(|err| log(&format!("no glass to arrange over: {err}")))
                    .ok()
                    .map(|made| (hwnd, made))
            });
        let look = config::get().arrange.filter(|_| look::lens().is_some());
        let backdrop = backdrop.map(|(hwnd, made)| match look {
            // Read once: the ring is up for a moment.
            Some(_) => {
                let reach = |from: i32, to: i32| (to - from) as f32 / scale;
                let reach = (reach(area.left, area.right), reach(area.top, area.bottom));
                made.with_panel_lens(hwnd, reach, false, cx)
            }
            None => made,
        });
        let liquid = (look.filter(|_| backdrop.as_ref().is_some_and(Backdrop::has_petals)))
            .map(|look| Liquid::new(look, &hold.read(cx).session));
        let pointer = hold.read(cx).pointer;
        let changes = cx.observe(&hold, |_, _, cx| cx.notify());
        if hold.read(cx).session.ring_screen().0 == at {
            let hold = hold.clone();
            window.on_next_frame(move |_, cx| hold.update(cx, Hold::catch_up));
        }
        View {
            hold,
            at,
            area,
            scale,
            pointer: (
                (pointer.0 - area.left) as f32 / scale,
                (pointer.1 - area.top) as f32 / scale,
            ),
            backdrop,
            glazed: None,
            liquid,
            drop: Vec::new(),
            floated: None,
            washed: Outline::default(),
            ring: Spring::new(0.0, OPEN),
            light: Spring::new(0.0, LEAVE),
            turn: Spring::new(0.0, TURN),
            spread: Spring::new(0.0, TURN),
            pane: Spring::new(0.0, LEAVE),
            edges: None,
            last_frame: None,
            closing: false,
            _changes: changes,
        }
    }

    /// A physical rectangle as logical pixels of this display: left, top, right, bottom.
    fn local(&self, rect: Rect) -> [f32; 4] {
        let across = |x: i32| (x - self.area.left) as f32 / self.scale;
        let down = |y: i32| (y - self.area.top) as f32 / self.scale;
        [
            across(rect.left),
            down(rect.top),
            across(rect.right),
            down(rect.bottom),
        ]
    }

    /// Send every spring where the hold now has it go.
    fn aim(&mut self, cx: &Context<Self>) {
        let hold = self.hold.read(cx);
        let session = &hold.session;
        let ringed = !hold.over && session.ring_screen().0 == self.at;
        let slot = session.slot();
        let to = (session.placement())
            .filter(|_| !hold.over && session.target_screen().0 == self.at)
            .map(|to| self.local(to.rect()));
        let from = self.local(session.window().frame);
        go(&mut self.ring, ringed);
        self.shine(slot);
        if let Some(liquid) = &mut self.liquid {
            liquid.aim(session);
        }
        go(&mut self.pane, to.is_some());
        let Some([left, top, right, bottom]) = to else {
            return;
        };
        // A gap is inset enough.
        let inset = (INSET - super::gap()).max(0.0);
        let to = [left + inset, top + inset, right - inset, bottom - inset];
        // The pane sets off from the window, or on another display grows out of its own middle.
        let here = |[left, top, right, bottom]: [f32; 4]| {
            let (width, height) = self.size();
            right > 0.0 && bottom > 0.0 && left < width && top < height
        };
        let start = if here(from) { from } else { shrunk(to) };
        match &mut self.edges {
            Some(edges) if self.pane.value > 1.0 => edges.glide_to(to),
            edges => edges.insert(Edges::new(start)).glide_to(to),
        }
    }

    /// Turn the light to `slot`'s side, all the way round for one with no side.
    fn shine(&mut self, slot: Option<Slot>) {
        let Some(slot) = slot else {
            return go(&mut self.light, false);
        };
        let (angle, spread) = match slot.sector() {
            Some(sector) => {
                let now = self.turn.value.to_radians();
                (turned_to(now, middle(sector)).to_degrees(), 45.0)
            }
            None => (self.turn.target, 360.0),
        };
        // Out until now, it comes on where it points rather than sweeping there.
        if self.light.value < 1.0 {
            self.turn = Spring::new(angle, TURN);
            self.spread = Spring::new(spread, TURN);
        }
        self.turn.set_target(angle);
        self.spread.set_target(spread);
        go(&mut self.light, true);
    }

    fn size(&self) -> (f32, f32) {
        (
            (self.area.right - self.area.left) as f32 / self.scale,
            (self.area.bottom - self.area.top) as f32 / self.scale,
        )
    }

    /// Step the springs, asking for another frame while any moves; once the hold is over and all
    /// have faded, the veil goes, from outside this draw.
    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = self.last_frame.map_or(1.0 / 120.0, |then| {
            now.duration_since(then).as_secs_f32() / config::get().slow_motion
        });
        let mut moving = false;
        for spring in [
            &mut self.ring,
            &mut self.light,
            &mut self.turn,
            &mut self.spread,
            &mut self.pane,
        ] {
            moving |= spring.step(dt);
        }
        if let Some(edges) = &mut self.edges {
            moving |= edges.step(dt);
        }
        if let Some(liquid) = &mut self.liquid {
            moving |= liquid.step(dt);
        }
        self.last_frame = moving.then_some(now);
        let faded = self.ring.value < 1.0 && self.pane.value < 1.0;
        if self.hold.read(cx).over && faded {
            if !self.closing {
                self.closing = true;
                cx.spawn_in(window, async move |_, cx| {
                    cx.update(|window, _| window.remove_window()).log_err();
                })
                .detach();
            }
        } else if moving {
            window.request_animation_frame();
        }
    }

    /// The middle of the ring as drawn, and its size as a share of the whole.
    fn ring_at(&self) -> (Point<Pixels>, f32) {
        let (width, height) = self.size();
        let reach = self.liquid.as_ref().map_or(RADIUS, Liquid::reach) + MARGIN;
        let keep = |at: f32, end: f32| at.max(reach).min((end - reach).max(reach));
        let share = self.ring.value / FULL;
        (
            point(
                px(keep(self.pointer.0, width)),
                px(keep(self.pointer.1, height)),
            ),
            FROM + (1.0 - FROM) * share,
        )
    }

    /// Put the glass behind the ring and the pane as they are drawn this frame. It can't fade, so
    /// it goes as soon as they start to.
    fn glaze(&mut self, cx: &mut Context<Self>) {
        let Some(backdrop) = &self.backdrop else {
            return;
        };
        let scale = self.scale;
        let shows = |spring: &Spring| spring.target > 0.0;
        let (centre, share) = self.ring_at();
        let radius = RADIUS * share * scale;
        let ring = shows(&self.ring).then(|| Outline {
            x: f32::from(centre.x) * scale - radius,
            y: f32::from(centre.y) * scale - radius,
            width: 2.0 * radius,
            height: 2.0 * radius,
            radius,
        });
        let pane = (self.edges.as_ref())
            .filter(|_| shows(&self.pane))
            .map(|edges| {
                let [left, top, right, bottom] = edges.sides();
                Outline {
                    x: left * scale,
                    y: top * scale,
                    width: (right - left).max(0.0) * scale,
                    height: (bottom - top).max(0.0) * scale,
                    radius: CORNER * scale,
                }
            });
        let glazed = [pane.unwrap_or_default(), ring.unwrap_or_default()];
        if self.glazed == Some(glazed) {
            return;
        }
        self.glazed = Some(glazed);
        let (body, small) = (backdrop.shape(), backdrop.capsule());
        let origin = (self.area.left, self.area.top);
        let size = (
            self.area.right - self.area.left,
            self.area.bottom - self.area.top,
        );
        cx.spawn(async move |_, _| {
            let [pane, ring] = glazed;
            body.set(origin, size, scale, pane, Bar::default(), false);
            small.set_capsule(origin, scale, ring);
        })
        .detach();
    }

    fn fill(&self, glass: u32, bare: Rgba) -> Rgba {
        let clear = (self.backdrop.as_ref()).is_some_and(|backdrop| !backdrop.is_bare(false));
        match clear {
            true => rgba(look::material().tint(glass)),
            false => bare,
        }
    }

    fn pane(&self, accent: u32) -> Option<AnyElement> {
        let shown = self.pane.value / FULL;
        let [left, top, right, bottom] = self.edges.as_ref().filter(|_| shown > 0.0)?.sides();
        let pane = div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px((right - left).max(0.0)))
            .h(px((bottom - top).max(0.0)))
            .rounded(px(CORNER))
            .bg(self.fill(PANE, faded(accent, WASH)))
            .border(px(BORDER))
            .border_color(faded(accent, 1.0))
            .opacity(shown.clamp(0.0, 1.0));
        Some(pane.into_any_element())
    }

    fn ring(&self, accent: u32, cx: &Context<Self>) -> Option<AnyElement> {
        let shown = (self.ring.value / FULL).clamp(0.0, 1.0);
        if shown <= 0.0 {
            return None;
        }
        let (centre, share) = self.ring_at();
        let radius = RADIUS * share;
        let light = Light {
            middle: self.turn.value.to_radians(),
            spread: self.spread.value.to_radians(),
            accent,
            alpha: self.light.value / FULL * shown,
        };
        let band = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| paint::band(bounds.center(), share, &light, window),
        )
        .absolute()
        .size_full();
        let ring = div()
            .absolute()
            .left(centre.x - px(radius))
            .top(centre.y - px(radius))
            .size(px(2.0 * radius))
            .rounded_full()
            .bg(self.fill(RING, rgba(RING_BARE)))
            .border_1()
            .border_color(rgba(EDGE))
            .opacity(shown)
            .flex()
            .items_center()
            .justify_center()
            .child(band)
            .children(self.hub(cx));
        Some(ring.into_any_element())
    }

    /// What the ring's middle shows: where the window would go, or the window's app.
    fn hub(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let hold = self.hold.read(cx);
        let session = &hold.session;
        if let Some(to) = session.placement() {
            let work = session.target_screen().1.work;
            let share =
                |at: i32, start: i32, end: i32| (at - start) as f32 / (end - start).max(1) as f32;
            let to = to.rect();
            let sides = [
                share(to.left, work.left, work.right),
                share(to.top, work.top, work.bottom),
                share(to.right, work.left, work.right),
                share(to.bottom, work.top, work.bottom),
            ];
            return Some(paint::screen(sides).into_any_element());
        }
        hold.icon.clone().map(|icon| {
            img(icon)
                .size(px(ICON))
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        })
    }

    fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.hold.read(cx).session.ring_screen().0 != self.at {
            return;
        }
        let offset = (
            f32::from(event.position.x) - self.pointer.0,
            f32::from(event.position.y) - self.pointer.1,
        );
        self.hold.update(cx, |hold, cx| hold.pointed(offset, cx));
    }

    fn clicked(&mut self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.hold.update(cx, |hold, cx| hold.clicked(cx));
    }

    /// The way out with the mouse, should the key's release never have come (the lock screen).
    fn called_off(&mut self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.defer(super::stop);
    }
}

fn go(spring: &mut Spring, shown: bool) {
    spring.set_config(if shown { OPEN } else { LEAVE });
    spring.set_target(if shown { FULL } else { 0.0 });
}

/// `sides` drawn in toward their middle by a tenth.
fn shrunk([left, top, right, bottom]: [f32; 4]) -> [f32; 4] {
    let (x, y) = ((right - left) / 20.0, (bottom - top) / 20.0);
    [left + x, top + y, right - x, bottom - y]
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.aim(cx);
        self.step(window, cx);
        if self.liquid.is_some() {
            self.glaze_liquid(cx);
        } else {
            self.glaze(cx);
        }
        let accent = self.hold.read(cx).accent;
        div()
            .id("arrange")
            .size_full()
            .relative()
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::clicked))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::called_off))
            .map(|veil| match self.liquid {
                Some(_) => veil.children(self.liquid(accent, cx)),
                None => (veil.children(self.pane(accent))).children(self.ring(accent, cx)),
            })
    }
}
