//! The ring: a disc of glass at the pointer, its sectors laid clockwise from the top as
//! `model::ring_menu` orders them. It takes the focus so the arrows, Enter and Escape work, and
//! closes when it loses it. Pointing lights a sector and a click picks it; Convert turns the ring
//! into the formats, and the middle or Escape goes back. There is at most one.

use std::f32::consts::{PI, TAU};
use std::path::PathBuf;

use gpui::{
    App, Context, FocusHandle, Global, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, Point, Subscription, WeakEntity, Window, WindowHandle, canvas, div, point, prelude::*,
    px, rgb, rgba,
};
use windows::Win32::Foundation::HWND;

use crate::frame::{Frame, Popup, Shape, open_window};
use crate::icons::{Icon, icon};
use crate::transform::Options;
use crate::{Island, win32};
use model::float::center_under;
use model::ring_menu::{Choice, Click, Pick, Ring, middle, sector_at};
use model::transform::Kind;

/// The disc's diameter, and the band of sectors inside it, in logical pixels.
const SIZE: f32 = 256.0;
const BAND: (f32, f32) = (46.0, 120.0);
/// Kept between the disc and the work area's edge.
const MARGIN: f32 = 8.0;
const LIT: u32 = 0xffffff2e;
const LINE: u32 = 0xffffff1a;
const DIM: u32 = 0xffffff8c;

struct Open(WindowHandle<RingView>);

impl Global for Open {}

pub struct RingView {
    island: WeakEntity<Island>,
    files: Vec<PathBuf>,
    ring: Ring,
    /// The sector under the pointer or the arrows.
    lit: Option<usize>,
    frame: Frame,
    focus: FocusHandle,
    /// The window in front when the shortcut was pressed, which gets the foreground back.
    previous: usize,
    closed: bool,
    _activation: Option<Subscription>,
}

/// Open the ring at the pointer for `files`, in place of one already up.
pub(super) fn open(cx: &mut App, island: WeakEntity<Island>, files: Vec<PathBuf>, previous: usize) {
    if let Some(handle) = cx.try_global::<Open>().map(|open| open.0) {
        handle
            .update(cx, |ring, window, _| ring.close(false, window))
            .ok();
    }
    let Some((cursor, work, scale)) = win32::cursor_monitor() else {
        return;
    };
    let side = (SIZE * scale).round() as i32;
    let margin = (MARGIN * scale).round() as i32;
    let center = center_under(cursor, (side, side), work, margin);
    let opened = open_window(
        cx,
        Popup {
            title: "topsy quick convert",
            origin: (center.0 - side / 2, center.1 - side / 2),
            size: (SIZE, SIZE),
            scale,
            activate: true,
            shape: Shape::Disc,
        },
        move |hwnd, frame, window, cx| {
            if let Some(hwnd) = hwnd {
                win32::bring_to_front(hwnd);
            }
            let focus = cx.focus_handle();
            window.focus(&focus);
            let activation =
                cx.observe_window_activation(window, |ring: &mut RingView, window, _| {
                    if !window.is_window_active() {
                        ring.close(false, window);
                    }
                });
            RingView {
                island,
                ring: Ring::new(&files),
                files,
                lit: None,
                frame,
                focus,
                previous,
                closed: false,
                _activation: Some(activation),
            }
        },
    );
    match opened {
        Ok(handle) => cx.set_global(Open(handle)),
        Err(err) => eprintln!("topsy: could not open Quick convert's ring: {err}"),
    }
}

/// A sector's words: its name, and a second line where the panel's label has one in brackets.
fn words(choice: Choice) -> (String, Option<String>) {
    match choice {
        Choice::Convert(_) => ("Convert".into(), None),
        Choice::Pick(Pick::Zip) => ("Zip".into(), None),
        Choice::Pick(Pick::Extract) => ("Extract".into(), None),
        Choice::Pick(Pick::More) => ("More…".into(), None),
        Choice::Pick(Pick::Convert { kind, format }) => {
            let label = Options::conversions(kind)
                .get(format)
                .copied()
                .unwrap_or_default();
            match label.split_once(" (") {
                Some((name, rest)) => (name.into(), Some(rest.trim_end_matches(')').into())),
                None => match label.split_once(' ') {
                    Some((name, _)) if kind == Kind::Pdf => (name.into(), Some("pages".into())),
                    Some(_) | None => (label.into(), None),
                },
            }
        }
    }
}

fn glyph(choice: Choice) -> Option<Icon> {
    match choice {
        Choice::Convert(_) => Some(Icon::Convert),
        Choice::Pick(Pick::Zip) => Some(Icon::Zip),
        Choice::Pick(Pick::Extract) => Some(Icon::FolderExport),
        Choice::Pick(Pick::More) => Some(Icon::Settings),
        Choice::Pick(Pick::Convert { .. }) => None,
    }
}

/// The band between `from` and `to` (radians clockwise from the top), about `centre`. Arcs are
/// drawn at most half a turn at a time, so a single sector can go all the way round.
fn sector(
    centre: Point<Pixels>,
    (inner, outer): (f32, f32),
    from: f32,
    to: f32,
) -> gpui::PathBuilder {
    let at = |radius: f32, angle: f32| {
        point(
            centre.x + px(radius * angle.sin()),
            centre.y - px(radius * angle.cos()),
        )
    };
    let halves = if to - from > PI { 2 } else { 1 };
    let step = (to - from) / halves as f32;
    let mut path = gpui::PathBuilder::fill();
    path.move_to(at(outer, from));
    for half in 1..=halves {
        let angle = from + step * half as f32;
        path.arc_to(
            point(px(outer), px(outer)),
            px(0.0),
            false,
            true,
            at(outer, angle),
        );
    }
    path.line_to(at(inner, to));
    for half in (0..halves).rev() {
        let angle = from + step * half as f32;
        path.arc_to(
            point(px(inner), px(inner)),
            px(0.0),
            false,
            false,
            at(inner, angle),
        );
    }
    path.close();
    path
}

impl RingView {
    fn close(&mut self, give_back: bool, window: &mut Window) {
        if self.closed {
            return;
        }
        self.closed = true;
        self._activation = None;
        if give_back {
            win32::restore_foreground(HWND(self.previous as *mut _));
        }
        window.remove_window();
    }

    fn back_or_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = Ring::new(&self.files);
        if self.ring == first {
            return self.close(true, window);
        }
        self.ring = first;
        self.lit = None;
        cx.notify();
    }

    fn choose(&mut self, sector: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.ring.click(sector) {
            Click::Miss => {}
            Click::Opened => {
                self.lit = None;
                cx.notify();
            }
            Click::Picked(pick) => {
                let (island, files) = (self.island.clone(), self.files.clone());
                self.close(true, window);
                // Out of this window's update: a run opens windows of its own.
                cx.defer(move |cx| {
                    if let Some(island) = island.upgrade() {
                        super::run(cx, &island, files, pick);
                    }
                });
            }
        }
    }

    /// The sector a point in the window is over.
    fn sector_at(&self, position: Point<Pixels>) -> Option<usize> {
        let half = SIZE / 2.0;
        let offset = (f32::from(position.x) - half, f32::from(position.y) - half);
        sector_at(offset, self.ring.choices().len(), BAND)
    }

    fn on_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let lit = self.sector_at(event.position);
        if lit != self.lit {
            self.lit = lit;
            cx.notify();
        }
    }

    fn on_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match self.sector_at(event.position) {
            Some(sector) => self.choose(sector, window, cx),
            None => self.back_or_close(window, cx),
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.ring.choices().len();
        if count == 0 || self.closed {
            return;
        }
        let step = |by: usize| match self.lit {
            Some(at) => (at + by) % count,
            None if by == 1 => 0,
            None => count - 1,
        };
        match event.keystroke.key.as_str() {
            "escape" | "backspace" => return self.back_or_close(window, cx),
            "enter" | "space" => {
                if let Some(at) = self.lit {
                    self.choose(at, window, cx);
                }
                return;
            }
            "right" | "down" | "tab" => self.lit = Some(step(1)),
            "left" | "up" => self.lit = Some(step(count - 1)),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn label(&self, at: usize, choice: Choice) -> impl IntoElement {
        let count = self.ring.choices().len();
        let angle = middle(at, count);
        let radius = (BAND.0 + BAND.1) / 2.0;
        let (x, y) = (
            SIZE / 2.0 + radius * angle.sin(),
            SIZE / 2.0 - radius * angle.cos(),
        );
        let (name, second) = words(choice);
        let width = 64.0;
        div()
            .absolute()
            .left(px(x - width / 2.0))
            .top(px(y - 20.0))
            .w(px(width))
            .h(px(40.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(3.0))
            .text_size(px(11.5))
            .line_height(px(13.0))
            .children(glyph(choice).map(|glyph| icon(glyph, 18.0, rgb(0xffffff))))
            .child(div().whitespace_nowrap().child(name))
            .children(second.map(|second| {
                div()
                    .text_size(px(9.5))
                    .text_color(rgba(DIM))
                    .whitespace_nowrap()
                    .child(second)
            }))
    }

    /// The middle: what the ring acts on, or the way back from the formats.
    fn hub(&self) -> impl IntoElement {
        let first = self.ring == Ring::new(&self.files);
        let words = match (first, self.files.as_slice()) {
            (false, _) => "Back".to_owned(),
            (true, [one]) => (one.file_name())
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            (true, files) => format!("{} files", files.len()),
        };
        let side = BAND.0 * 2.0 - 12.0;
        div()
            .absolute()
            .left(px((SIZE - side) / 2.0))
            .top(px((SIZE - side) / 2.0))
            .size(px(side))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.0))
            .text_color(rgba(DIM))
            .when(!first, |hub| {
                hub.child(icon(Icon::ChevronLeft, 16.0, rgba(DIM)))
            })
            .when(first, |hub| {
                hub.child(div().max_w(px(side)).truncate().child(words))
            })
    }
}

impl Render for RingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame
            .sync(SIZE, SIZE, 0.0, window.scale_factor(), false, cx);
        let viewport = window.viewport_size();
        let count = self.ring.choices().len();
        let lit = self.lit;
        let bands = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let centre = bounds.center();
                let width = TAU / count.max(1) as f32;
                if let Some(at) = lit {
                    let from = middle(at, count) - width / 2.0;
                    if let Ok(path) = sector(centre, BAND, from, from + width).build() {
                        window.paint_path(path, rgba(LIT));
                    }
                }
                if count > 1 {
                    for at in 0..count {
                        let angle = middle(at, count) - width / 2.0;
                        let mut line = gpui::PathBuilder::stroke(px(1.0));
                        let point_at = |radius: f32| {
                            point(
                                centre.x + px(radius * angle.sin()),
                                centre.y - px(radius * angle.cos()),
                            )
                        };
                        line.move_to(point_at(BAND.0));
                        line.line_to(point_at(BAND.1));
                        if let Ok(path) = line.build() {
                            window.paint_path(path, rgba(LINE));
                        }
                    }
                }
            },
        )
        .absolute()
        .size_full();
        let labels: Vec<_> = (self.ring.choices().iter().copied().enumerate())
            .map(|(at, choice)| self.label(at, choice).into_any_element())
            .collect();
        let content = div()
            .relative()
            .size_full()
            .text_color(rgb(0xffffff))
            .child(bands)
            .children(labels)
            .child(self.hub())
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
            .children(self.frame.draw(viewport, SIZE, content, None))
    }
}
