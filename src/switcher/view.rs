//! The switcher's panel: the frame's glass, and a card per window holding its thumbnail and
//! title. DWM draws each thumbnail into the window and may draw it under GPUI's drawing rather
//! than over it, so the glass and the cards are painted with the thumbnails cut out and nothing
//! of GPUI's covers one.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use gpui::{
    AnyElement, Context, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Render,
    ScrollEvent, Window, canvas, div, point, prelude::*, px, rgba, size,
};

use super::shape::{Outline, Shape, THUMB_RADIUS};
use super::{Pictures, Program};
use crate::config;
use crate::frame::Frame;
use crate::log::LogErr;
use crate::os::HWND;
use crate::os::switcher::{self as os_switcher, Thumbs, Window as Shown};
use gpui_glass::glide::Glide;
use model::float::Rect;
use model::switcher::{Grid, Heard, Motion, Sizes, fit};

mod cards;

/// A minimized window's stand-in picture.
const STAND_IN: u32 = 0xffffff14;
const TEXT: u32 = 0xfffffff0;
/// The highlight's corners, and how far it reaches past its card, logical pixels.
const HIGHLIGHT_RADIUS: f32 = 18.0;
const HIGHLIGHT_REACH: f32 = 3.0;
/// The faint face under the chosen card, which its glass goes over.
const FACE: u32 = 0xffffff29;

pub(crate) struct View {
    frame: Frame,
    windows: Vec<Shown>,
    grid: Grid,
    sizes: Sizes,
    scale: f32,
    thumbs: Thumbs,
    /// Where each thumbnail was last put and how opaque, so DWM is told only of changes.
    placed: HashMap<usize, (Rect, u8)>,
    programs: HashMap<PathBuf, Program>,
    /// Pictures of the windows DWM draws none of: the minimized ones, and on Linux all.
    snaps: Pictures,
    /// Where the pointer was first seen: it chooses a card only once it moves, so a panel
    /// opening under a still pointer keeps the window Alt+Tab chose.
    pointer: Option<Point<Pixels>>,
    /// The panel grows open and folds away as the notch does.
    motion: Motion,
    /// The chosen card's highlight, gliding from card to card; none while its card is scrolled out.
    highlight: Option<Glide>,
    last_frame: Option<Instant>,
    /// Where the cards' grid sits in the window this frame, logical pixels: the window springs
    /// around it while the grid stays put.
    inset: Point<Pixels>,
    closing: bool,
    removing: bool,
}

impl View {
    #[expect(
        clippy::too_many_arguments,
        reason = "the panel's state, made in one place"
    )]
    pub(super) fn new(
        hwnd: Option<HWND>,
        frame: Frame,
        windows: Vec<Shown>,
        grid: Grid,
        sizes: Sizes,
        scale: f32,
        (programs, incoming): (
            HashMap<PathBuf, Program>,
            async_channel::Receiver<(PathBuf, Program)>,
        ),
        (snaps, pictured): (Pictures, async_channel::Receiver<usize>),
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |view, cx| {
            while let Ok((exe, program)) = incoming.recv().await {
                let alive = view.update(cx, |view, cx| {
                    super::remember(exe.clone(), program.clone(), cx);
                    view.programs.insert(exe, program);
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |view, cx| {
            while let Ok(id) = pictured.recv().await {
                if view.update(cx, |view, cx| view.pictured(id, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        let size = sizes.panel(grid.columns(), grid.rows_in_view());
        let motion = Motion::opening((size.0 as f32 / scale, size.1 as f32 / scale));
        Self {
            frame,
            windows,
            grid,
            sizes,
            scale,
            thumbs: Thumbs::new(hwnd.unwrap_or_default()),
            placed: HashMap::new(),
            programs,
            snaps,
            pointer: None,
            motion,
            highlight: None,
            last_frame: None,
            inset: point(px(0.0), px(0.0)),
            closing: false,
            removing: false,
        }
    }

    /// Window `id` has a new picture.
    fn pictured(&mut self, id: usize, cx: &mut Context<Self>) {
        if !self.windows.iter().any(|shown| shown.id == id) {
            return;
        }
        let picture = os_switcher::snap(id).and_then(|snap| super::picture(&snap));
        if let Some(picture) = picture
            && let Some((old, _)) = self.snaps.insert(id, picture)
        {
            cx.drop_image(old, None);
        }
        cx.notify();
    }

    pub(super) fn heard(&mut self, heard: Heard, cx: &mut Context<Self>) {
        match heard {
            Heard::Open { .. } => {}
            Heard::Go(step) => {
                self.grid.go(step);
                cx.notify();
            }
            Heard::Commit => self.finish(true, cx),
            Heard::Cancel => self.finish(false, cx),
        }
    }

    /// Switch to the chosen window if `switch`, and fold the panel away; the window goes once
    /// it has folded.
    fn finish(&mut self, switch: bool, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        if switch && let Some(at) = self.grid.chosen() {
            os_switcher::activate(self.windows[at].id);
        }
        super::closed(cx);
        self.motion.fold();
        cx.notify();
    }

    /// The panel's own size, logical pixels.
    fn size(&self) -> (f32, f32) {
        let (width, height) = (self.sizes).panel(self.grid.columns(), self.grid.rows_in_view());
        (width as f32 / self.scale, height as f32 / self.scale)
    }

    /// Step the motion, asking for another frame while it moves; once folded, the window goes,
    /// from outside this draw.
    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = (self.last_frame).map_or(1.0 / 120.0, |then| {
            now.duration_since(then).as_secs_f32() / config::get().slow_motion
        });
        let gliding = self.highlight.as_mut().is_some_and(|glide| glide.step(dt));
        let moving = self.motion.step(dt) | gliding;
        self.last_frame = moving.then_some(now);
        if moving {
            window.request_animation_frame();
        } else if self.motion.folded() && !self.removing {
            self.removing = true;
            cx.spawn_in(window, async move |_, cx| {
                cx.update(|window, _| window.remove_window()).log_err();
            })
            .detach();
        }
    }

    /// Tell DWM where each thumbnail in view goes and how much of it shows, and hide the ones
    /// scrolled out or not yet faded in.
    fn place_thumbnails(&mut self, shown: f32) {
        let opacity = (shown * 255.0).round() as u8;
        let inset = (
            (f32::from(self.inset.x) * self.scale).round() as i32,
            (f32::from(self.inset.y) * self.scale).round() as i32,
        );
        for (at, listed) in self.windows.iter().enumerate() {
            let slot = (self.grid.slot(at)).filter(|_| listed.live && opacity > 0);
            let Some((column, row)) = slot else {
                if self.placed.remove(&listed.id).is_some() {
                    self.thumbs.hide(listed.id);
                }
                continue;
            };
            let cell = self.sizes.cell(column, row);
            let fitted = match self.thumbs.source_size(listed.id) {
                Some(source) => fit(source, cell),
                None => cell,
            };
            let to = Rect {
                left: fitted.left + inset.0,
                top: fitted.top + inset.1,
                right: fitted.right + inset.0,
                bottom: fitted.bottom + inset.1,
            };
            if self.placed.get(&listed.id) != Some(&(to, opacity)) {
                self.thumbs.show(listed.id, to, opacity);
                self.placed.insert(listed.id, (to, opacity));
            }
        }
    }

    /// The card under `position`, if any.
    fn card_at(&self, position: Point<Pixels>) -> Option<usize> {
        let position = position - self.inset;
        let (x, y) = (
            (f32::from(position.x) * self.scale) as i32,
            (f32::from(position.y) * self.scale) as i32,
        );
        self.grid.in_view().find(|&at| {
            self.grid.slot(at).is_some_and(|(column, row)| {
                let card = self.sizes.card(column, row);
                (card.left..card.right).contains(&x) && (card.top..card.bottom).contains(&y)
            })
        })
    }

    fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        // The window grows under a still pointer, which moves it within the window.
        if !self.motion.landed() {
            return;
        }
        let first = *self.pointer.get_or_insert(event.position);
        if first == event.position {
            return;
        }
        if let Some(at) = self.card_at(event.position)
            && self.grid.chosen() != Some(at)
        {
            self.grid.choose(at);
            cx.notify();
        }
    }

    fn clicked(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.closing
            && let Some(at) = self.card_at(event.position)
        {
            self.grid.choose(at);
            self.finish(true, cx);
        }
    }

    fn middle_clicked(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.closing
            && let Some(at) = self.card_at(event.position)
        {
            self.close_window(at, cx);
        }
    }

    /// Ask window `at` to close, and close the gap it leaves.
    fn close_window(&mut self, at: usize, cx: &mut Context<Self>) {
        let gone = self.windows.remove(at);
        os_switcher::close(gone.id);
        self.thumbs.forget(gone.id);
        self.placed.remove(&gone.id);
        self.grid.remove(at);
        self.motion.resize(self.size());
        cx.notify();
    }

    fn scrolled(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let page = size(px(40.0), px(40.0 * self.grid.rows_in_view() as f32));
        let rows = f32::from(event.delta.pixel_delta(px(40.0), page).y) / -40.0;
        let rows = rows.round() as isize;
        if rows != 0 {
            self.grid.scroll(rows);
            cx.notify();
        }
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_chosen();
        self.step(window, cx);
        let (width, height) = self.motion.drawn();
        self.frame
            .sync(width, height, 0.0, window.scale_factor(), true, cx);
        // The window takes its new size a frame later (and opens at its whole size): draw the
        // panel no bigger than either, in the window's middle, with the grid held in the middle
        // too, dropping into place as it fades in.
        let viewport = window.viewport_size();
        let (window_width, window_height) = (f32::from(viewport.width), f32::from(viewport.height));
        let (outer_width, outer_height) = (width.min(window_width), height.min(window_height));
        let (inner_width, inner_height) = self.size();
        self.inset = point(
            px((window_width - inner_width) / 2.0),
            px((window_height - inner_height) / 2.0 - self.motion.drop(height)),
        );
        let shown = self.motion.shown(height);
        self.place_thumbnails(shown);
        let cards: Vec<(usize, Rect, Rect)> = (self.grid.in_view())
            .filter_map(|at| {
                let (column, row) = self.grid.slot(at)?;
                Some((
                    at,
                    self.sizes.card(column, row),
                    self.sizes.cell(column, row),
                ))
            })
            .collect();
        let (left, top) = (f32::from(self.inset.x), f32::from(self.inset.y));
        let moved = |outline: Outline| Outline {
            left: outline.left + left,
            top: outline.top + top,
            right: outline.right + left,
            bottom: outline.bottom + top,
        };
        let holes: Vec<Outline> = (cards.iter())
            .filter_map(|&(at, ..)| self.placed.get(&self.windows[at].id))
            .map(|&(hole, _)| self.logical_rect(hole))
            .collect();
        let panel = Outline {
            left: (window_width - outer_width) / 2.0,
            top: (window_height - outer_height) / 2.0,
            right: (window_width + outer_width) / 2.0,
            bottom: (window_height + outer_height) / 2.0,
        };
        let mut shapes = vec![Shape {
            outline: panel,
            radius: self.frame.float_radius(outer_height),
            holes,
            fill: self.frame.body_fill(outer_height),
        }];
        let mut stand_in = rgba(STAND_IN);
        stand_in.a *= shown;
        shapes.extend(
            (cards.iter())
                .filter(|&&(at, ..)| {
                    let listed = &self.windows[at];
                    !listed.live && !self.snaps.contains_key(&listed.id)
                })
                .map(|&(_, _, cell)| Shape {
                    outline: moved(self.logical_rect(cell)),
                    radius: THUMB_RADIUS,
                    holes: Vec::new(),
                    fill: stand_in.into(),
                }),
        );
        let surfaces = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                for shape in &shapes {
                    shape.paint(bounds.origin, window);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let stand_ins: Vec<AnyElement> = (cards.iter())
            .filter_map(|&(at, _, cell)| self.stand_in(at, cell))
            .collect();
        let labels: Vec<AnyElement> = (cards.iter())
            .map(|&(at, _, cell)| self.label(at, cell))
            .collect();
        let grid_height = (self.sizes)
            .panel(self.grid.columns(), self.grid.rows_in_view())
            .1;
        let grid = div()
            .absolute()
            .left(self.inset.x)
            .top(self.inset.y)
            .w(px(inner_width))
            .h(px(inner_height))
            .opacity(shown)
            .children(self.face())
            .children(stand_ins)
            .children(labels)
            .children(self.lens())
            .children(self.scrollbar(grid_height));
        let rim = self.frame.rim(outer_height).map(|rim| {
            div()
                .absolute()
                .left(px(panel.left))
                .top(px(panel.top))
                .w(px(outer_width))
                .h(px(outer_height))
                .child(rim)
        });
        div()
            .id("switcher")
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::clicked))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::middle_clicked))
            .on_scroll(cx.listener(Self::scrolled))
            .child(surfaces)
            .child(grid)
            .children(rim)
    }
}
