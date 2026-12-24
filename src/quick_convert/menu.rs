//! The menu: a bar of clear glass at the pointer, the files at its left and what to do with them
//! beside them, as `model::convert_menu` lays it out. Convert grows the bar into a panel of formats;
//! Escape or its button shrinks it back. It takes the focus so the arrows, Enter and Escape work, and
//! closes when it loses it. There is at most one.
//!
//! A drop of glass glides to what is pointed at. Pressed, it swells and can be dragged to another
//! choice; letting go picks. Nothing repaints once it all settles.

use std::path::PathBuf;
use std::time::Instant;

use crate::os::HWND;
use gpui::{
    AnyElement, App, Context, Div, FocusHandle, FontWeight, Glass, Global, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Subscription,
    WeakEntity, Window, WindowHandle, div, prelude::*, px, rgb, rgba,
};

use super::preview::{self, Preview, glyph, load, words};
use crate::frame::{Frame, Popup, Shape, open_window, when_open};
use crate::icons::{Icon, icon};
use crate::log::LogErr;
use crate::{Island, os, sheen};
use model::convert_menu::{Choice, Click, Layout, Menu, Pick, REVEAL, Way, reveal};
use model::float::{Rect, center_under};
use model::glide::{Glide, Place};
use model::spring::{Spring, SpringConfig};

/// Kept between the menu and the work area's edge.
const MARGIN: f32 = 8.0;
/// The bar opens from this share of its width and folds back to it.
const FROM: f32 = 0.6;
/// Showing and hiding, and the drop swelling: quick, not bouncing. These springs run 0 to 100.
const FADE: SpringConfig = SpringConfig {
    stiffness: 700.0,
    damping: 50.0,
    mass: 1.0,
};
/// How far a pressed drop reaches past its choice, logical pixels.
const SWELL: f32 = 4.0;
/// How close the drop comes to a choice before that shows over the glass, logical pixels.
const NEAR: f32 = 12.0;
/// The faint fill under the drop, and the drop's most round corners.
const FACE: u32 = 0xffffff29;
const RADIUS: f32 = 24.0;

struct Open(WindowHandle<MenuView>);

impl Global for Open {}

pub struct MenuView {
    island: WeakEntity<Island>,
    files: Vec<PathBuf>,
    menu: Menu,
    layout: Layout,
    preview: Preview,
    /// The choice under the pointer or the arrows, and whether the pointer is down on it.
    lit: Option<usize>,
    pressed: bool,
    width: Spring,
    height: Spring,
    /// How much of what is in the glass shows, of the drop, and how pressed that is.
    shown: Spring,
    drop: Spring,
    press: Spring,
    /// Where the drop is; none before it was first anywhere.
    glide: Option<Glide>,
    /// When the choices on show began coming in.
    shown_at: Instant,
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

/// The most room the menu for `files` takes: the bar's, or the formats' it can grow into.
fn reach(menu: &Menu) -> (f32, f32) {
    let first = menu.layout().size;
    let grown = (0..menu.choices().len()).filter_map(|at| {
        let mut menu = menu.clone();
        match menu.click(at) {
            Click::Opened => Some(menu.layout().size),
            Click::Miss | Click::Picked(_) => None,
        }
    });
    grown.fold(first, |most, size| (most.0.max(size.0), most.1.max(size.1)))
}

/// Open the menu for `files` with its first choice at the pointer, which is in `place` with its
/// display's work area and scale, instead of one already up.
pub(super) fn open(
    cx: &mut App,
    island: WeakEntity<Island>,
    files: Vec<PathBuf>,
    previous: usize,
    (cursor, work, scale): ((i32, i32), Rect, f32),
) {
    if let Some(handle) = cx.try_global::<Open>().map(|open| open.0) {
        handle.update(cx, |menu, _, cx| menu.close(false, cx)).ok();
    }
    let menu = Menu::new(&files);
    let layout = menu.layout();
    let size = reach(&menu);
    let physical = |length: f32| (length * scale).round() as i32;
    let whole = (physical(size.0), physical(size.1));
    // The bar grows evenly round its middle, so that is what the pointer is off.
    let off = (layout.cells.first()).map_or(0.0, |cell| {
        cell.left + cell.width / 2.0 - layout.size.0 / 2.0
    });
    let center = center_under(
        (cursor.0 - physical(off), cursor.1),
        whole,
        work,
        physical(MARGIN),
    );
    let opened = open_window(
        cx,
        Popup {
            title: "Breve quick convert",
            origin: (center.0 - whole.0 / 2, center.1 - whole.1 / 2),
            size,
            scale,
            activate: true,
            shape: Shape::Bar,
        },
        move |hwnd, frame, window, cx| {
            if let Some(hwnd) = hwnd {
                os::bring_to_front(hwnd);
            }
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            let activation =
                cx.observe_window_activation(window, |menu: &mut MenuView, window, cx| {
                    if !window.is_window_active() {
                        menu.close(false, cx);
                    }
                });
            let previews = load(files.clone(), (160.0 * scale).round() as i32);
            cx.spawn(async move |menu, cx| {
                if let Ok(preview) = previews.recv().await {
                    menu.update(cx, |menu, cx| {
                        menu.preview = preview;
                        cx.notify();
                    })
                    .ok();
                }
            })
            .detach();
            let mut width = Spring::new(layout.size.0 * FROM, SpringConfig::OPEN);
            width.set_target(layout.size.0);
            let mut shown = Spring::new(0.0, FADE);
            shown.set_target(100.0);
            MenuView {
                island,
                files,
                width,
                height: Spring::new(layout.size.1, SpringConfig::OPEN),
                menu,
                layout,
                preview: Preview::default(),
                lit: None,
                pressed: false,
                shown,
                drop: Spring::new(0.0, FADE),
                press: Spring::new(0.0, FADE),
                glide: None,
                shown_at: Instant::now(),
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
        Err(err) => eprintln!("breve: could not open Quick convert's menu: {err}"),
    });
}

impl MenuView {
    /// Fold the menu away; the window goes once it has. With `give_back`, the window that was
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
        self.width.set_config(SpringConfig::FOLD);
        self.width.set_target(self.layout.size.0 * FROM);
        self.shown.set_target(0.0);
        self.last_frame = None;
        cx.notify();
    }

    /// Put `menu` on show: the glass grows or shrinks to it, its choices coming in.
    fn show(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.layout = menu.layout();
        self.menu = menu;
        self.width.set_target(self.layout.size.0);
        self.height.set_target(self.layout.size.1);
        self.lit = None;
        self.drop = Spring::new(0.0, FADE);
        self.shown_at = Instant::now();
        cx.notify();
    }

    fn back_or_close(&mut self, cx: &mut Context<Self>) {
        if self.layout.back.is_none() {
            return self.close(true, cx);
        }
        self.show(Menu::new(&self.files), cx);
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        let mut menu = self.menu.clone();
        match menu.click(at) {
            Click::Miss => {}
            Click::Opened => self.show(menu, cx),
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

    fn light(&mut self, lit: Option<usize>, cx: &mut Context<Self>) {
        if lit == self.lit {
            return;
        }
        self.lit = lit;
        match lit.and_then(|at| self.layout.cells.get(at)).copied() {
            Some(cell) => {
                match &mut self.glide {
                    Some(glide) if self.drop.value > 5.0 => glide.to(cell),
                    Some(_) | None => self.glide = Some(Glide::new(cell)),
                }
                self.drop.set_target(100.0);
            }
            None => self.drop.set_target(0.0),
        }
        cx.notify();
    }

    fn press(&mut self, pressed: bool, cx: &mut Context<Self>) {
        self.pressed = pressed;
        self.press.set_target(if pressed { 100.0 } else { 0.0 });
        cx.notify();
    }

    fn on_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.closing {
            self.light(self.layout.hit(at(event.position)), cx);
        }
    }

    fn on_down(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        if self.layout.is_back(at(event.position)) {
            return self.back_or_close(cx);
        }
        self.light(self.layout.hit(at(event.position)), cx);
        self.press(self.lit.is_some(), cx);
    }

    fn on_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.closing || !self.pressed {
            return;
        }
        self.press(false, cx);
        if let Some(picked) = self.layout.hit(at(event.position)) {
            self.choose(picked, cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        let way = match event.keystroke.key.as_str() {
            "escape" | "backspace" => return self.back_or_close(cx),
            "enter" | "space" => {
                if let Some(at) = self.lit {
                    self.choose(at, cx);
                }
                return;
            }
            "right" | "tab" => Way::Next,
            "left" => Way::Previous,
            "down" => Way::Down,
            "up" => Way::Up,
            _ => return,
        };
        cx.stop_propagation();
        self.light(self.layout.moved(self.lit, way), cx);
    }

    /// Step the springs, asking for another frame while anything moves. Once the menu has faded,
    /// the window goes, from outside this draw.
    fn step(&mut self, now: Instant, window: &mut Window, cx: &mut Context<Self>) {
        let dt = (self.last_frame).map_or(1.0 / 120.0, |t| now.duration_since(t).as_secs_f32());
        let mut moving = false;
        for spring in [
            &mut self.shown,
            &mut self.width,
            &mut self.height,
            &mut self.drop,
            &mut self.press,
        ] {
            moving |= spring.step(dt);
        }
        moving |= self.glide.as_mut().is_some_and(|glide| glide.step(dt));
        moving |= now.duration_since(self.shown_at).as_secs_f32() < REVEAL;
        if self.closing {
            moving = self.shown.value > 1.0;
        }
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

    /// The drop's box and corners: its fill goes under the choices, its glass over them.
    fn drop(&self) -> Option<(Div, Pixels)> {
        let place = self.glide.as_ref()?.place();
        let out = SWELL * self.press.value / 100.0;
        let share = (self.drop.value / 100.0).clamp(0.0, 1.0);
        let (width, height) = (place.width + 2.0 * out, place.height + 2.0 * out);
        let radius = px((height / 2.0).min(RADIUS + out));
        let drop = (share > 0.0).then(|| {
            div()
                .absolute()
                .left(px(place.left - out))
                .top(px(place.top - out))
                .w(px(width))
                .h(px(height))
                .rounded(radius)
                .opacity(share)
        })?;
        Some((drop, radius))
    }

    /// How nearly the drop is where `cell` is, 0 to 1.
    fn settled(&self, cell: &Place) -> f32 {
        let Some(place) = self.glide.as_ref().map(Glide::place) else {
            return 0.0;
        };
        let across = (place.left + place.width / 2.0) - (cell.left + cell.width / 2.0);
        let down = (place.top + place.height / 2.0) - (cell.top + cell.height / 2.0);
        let near = 1.0 - across.hypot(down) / NEAR;
        near.clamp(0.0, 1.0) * (self.drop.value / 100.0).clamp(0.0, 1.0)
    }

    /// Everything in the glass, laid from its top left corner.
    fn content(&self, now: Instant) -> AnyElement {
        let elapsed = now.duration_since(self.shown_at).as_secs_f32();
        let count = self.layout.cells.len();
        // A choice the drop has settled on is over the glass, clear of its bent rim; what it glides
        // across is under it.
        let (mut under, mut over) = (Vec::new(), Vec::new());
        for (at, (choice, cell)) in (self.menu.choices().iter().zip(&self.layout.cells)).enumerate()
        {
            let shown = reveal(elapsed, at, count);
            let settled = self.settled(cell);
            if settled < 1.0 {
                under.push(label(*choice, cell, shown, 1.0 - settled));
            }
            if settled > 0.0 {
                over.push(label(*choice, cell, shown, settled));
            }
        }
        let back = self.layout.back.map(|back| {
            sheen::button(placed(&back).id("back"))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .opacity(reveal(elapsed, 0, count))
                .child(icon(Icon::ChevronLeft, 16.0, rgb(0xffffff)))
        });
        let face = self.drop().map(|(drop, _)| drop.bg(rgba(FACE)));
        let lens =
            (self.drop()).map(|(drop, radius)| drop.child(Glass::default().corner_radius(radius)));
        let formats = self.layout.back.is_some();
        div()
            .relative()
            .size_full()
            .opacity((self.shown.value / 100.0).clamp(0.0, 1.0))
            .child(preview::files(&self.files, &self.preview, formats))
            .children(back)
            .children(face)
            .children(under)
            .children(lens)
            .children(over)
            .into_any_element()
    }
}

/// `position` in the window as the layout counts it.
fn at(position: Point<Pixels>) -> (f32, f32) {
    (position.x.into(), position.y.into())
}

fn placed(place: &Place) -> Div {
    div()
        .absolute()
        .left(px(place.left))
        .top(px(place.top))
        .w(px(place.width))
        .h(px(place.height))
}

/// A choice's icon and words, `shown` of the way in and `share` of them here.
fn label(choice: Choice, cell: &Place, shown: f32, share: f32) -> Div {
    let (name, second) = words(choice);
    let rise = 6.0 * (1.0 - shown);
    placed(cell)
        .top(px(cell.top + rise))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(2.0))
        .opacity(shown * share)
        .text_color(rgb(0xffffff))
        .children(glyph(choice).map(|glyph| icon(glyph, 18.0, rgb(0xffffff))))
        .child(
            div()
                .text_size(px(if glyph(choice).is_some() { 11.0 } else { 13.0 }))
                .line_height(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .child(name),
        )
        .children(second.map(|second| {
            div()
                .text_size(px(10.0))
                .line_height(px(12.0))
                .text_color(rgba(0xffffffb3))
                .whitespace_nowrap()
                .child(second)
        }))
}

impl Render for MenuView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.step(now, window, cx);
        let (width, height) = (self.width.value.max(1.0), self.height.value.max(1.0));
        self.frame
            .sync(width, height, 0.0, window.scale_factor(), true, cx);
        let viewport = window.viewport_size();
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
                cx.listener(|menu, _, _, cx| menu.press(false, cx)),
            )
            .children(self.frame.draw(viewport, height, self.content(now), None))
    }
}
