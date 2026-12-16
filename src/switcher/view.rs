//! The switcher's panel: the frame's glass, and a card per window holding its thumbnail and
//! title. DWM draws each thumbnail into the window and may draw it under GPUI's drawing rather
//! than over it, so the glass and the cards are laid in pieces around the thumbnails
//! (`model::switcher::fill`) and nothing of GPUI's covers one.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{
    AnyElement, Background, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, Point, Render, ScrollEvent, Window, div, img, prelude::*, px, rgba,
};

use super::Program;
use crate::frame::Frame;
use crate::icons::{Icon, icon};
use crate::os::HWND;
use crate::os::switcher::{self as os_switcher, Thumbs, Window as Shown};
use model::float::Rect;
use model::switcher::{Grid, Heard, ROWS, Sizes, fill, fit};

/// The cards over the glass, the chosen card, and the chosen card's ring.
const CARD: u32 = 0xffffff0d;
const CHOSEN: u32 = 0xffffff1f;
const RING: u32 = 0x4d8dffff;
const TEXT: u32 = 0xffffffe0;
const DIM: u32 = 0xffffff70;
/// A card's corners, and the ring's width and its gap from the card, logical pixels.
const CARD_RADIUS: f32 = 14.0;
const RING_WIDTH: f32 = 2.0;
const RING_GAP: f32 = 2.0;

pub(crate) struct View {
    frame: Frame,
    windows: Vec<Shown>,
    grid: Grid,
    sizes: Sizes,
    scale: f32,
    thumbs: Thumbs,
    /// Where each thumbnail was last put, so DWM is told only of changes.
    placed: HashMap<usize, Rect>,
    programs: HashMap<PathBuf, Program>,
    /// Where the pointer was first seen: it chooses a card only once it moves, so a panel
    /// opening under a still pointer keeps the window Alt+Tab chose.
    pointer: Option<Point<Pixels>>,
    closing: bool,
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
        Self {
            frame,
            windows,
            grid,
            sizes,
            scale,
            thumbs: Thumbs::new(hwnd.unwrap_or_default()),
            placed: HashMap::new(),
            programs,
            pointer: None,
            closing: false,
        }
    }

    pub(super) fn heard(&mut self, heard: Heard, window: &mut Window, cx: &mut Context<Self>) {
        match heard {
            Heard::Open { .. } => {}
            Heard::Go(step) => {
                self.grid.go(step);
                cx.notify();
            }
            Heard::Commit => self.finish(true, window, cx),
            Heard::Cancel => self.finish(false, window, cx),
        }
    }

    /// Put the panel away, switching to the chosen window if `switch`.
    fn finish(&mut self, switch: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        if switch && let Some(at) = self.grid.chosen() {
            os_switcher::activate(self.windows[at].id);
        }
        super::closed(cx);
        window.remove_window();
    }

    /// Tell DWM where each thumbnail in view goes, and hide the ones scrolled out.
    fn place_thumbnails(&mut self) {
        for (at, shown) in self.windows.iter().enumerate() {
            let slot = self.grid.slot(at).filter(|_| !shown.minimized);
            let Some((column, row)) = slot else {
                if self.placed.remove(&shown.id).is_some() {
                    self.thumbs.hide(shown.id);
                }
                continue;
            };
            let cell = self.sizes.cell(column, row);
            let to = match self.thumbs.source_size(shown.id) {
                Some(source) => fit(source, cell),
                None => cell,
            };
            if self.placed.get(&shown.id) != Some(&to) {
                self.thumbs.show(shown.id, to);
                self.placed.insert(shown.id, to);
            }
        }
    }

    /// The card under `position`, if any.
    fn card_at(&self, position: Point<Pixels>) -> Option<usize> {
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

    fn clicked(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(at) = self.card_at(event.position) {
            self.grid.choose(at);
            self.finish(true, window, cx);
        }
    }

    fn middle_clicked(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(at) = self.card_at(event.position) {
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
        cx.notify();
    }

    fn scrolled(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let rows = f32::from(event.delta.pixel_delta(px(40.0)).y) / -40.0;
        let rows = rows.round() as isize;
        if rows != 0 {
            self.grid.scroll(rows);
            cx.notify();
        }
    }

    fn logical(&self, v: i32) -> Pixels {
        px(v as f32 / self.scale)
    }

    /// `area` covered around `holes` by pieces painted with `paint`, round at `area`'s corners.
    fn pieces(
        &self,
        area: Rect,
        holes: &[Rect],
        radius: Pixels,
        paint: impl Fn(Rect) -> Background,
    ) -> Vec<AnyElement> {
        let size = (area.right - area.left, area.bottom - area.top);
        let shift = |rect: &Rect, by: i32, down: i32| Rect {
            left: rect.left + by,
            top: rect.top + down,
            right: rect.right + by,
            bottom: rect.bottom + down,
        };
        let inside: Vec<Rect> = (holes.iter())
            .map(|hole| shift(hole, -area.left, -area.top))
            .collect();
        fill(size, &inside)
            .into_iter()
            .map(|piece| {
                let at = shift(&piece, area.left, area.top);
                let mut part = div()
                    .absolute()
                    .left(self.logical(at.left))
                    .top(self.logical(at.top))
                    .w(self.logical(at.right - at.left))
                    .h(self.logical(at.bottom - at.top))
                    .bg(paint(at));
                let (left, right) = (piece.left == 0, piece.right == size.0);
                if piece.top == 0 {
                    part = part.when(left, |part| part.rounded_tl(radius));
                    part = part.when(right, |part| part.rounded_tr(radius));
                }
                if piece.bottom == size.1 {
                    part = part.when(left, |part| part.rounded_bl(radius));
                    part = part.when(right, |part| part.rounded_br(radius));
                }
                part.into_any_element()
            })
            .collect()
    }

    fn ring(&self, card: Rect) -> AnyElement {
        let out = RING_WIDTH + RING_GAP;
        div()
            .absolute()
            .left(self.logical(card.left) - px(out))
            .top(self.logical(card.top) - px(out))
            .w(self.logical(card.right - card.left) + px(2.0 * out))
            .h(self.logical(card.bottom - card.top) + px(2.0 * out))
            .border(px(RING_WIDTH))
            .border_color(rgba(RING))
            .rounded(px(CARD_RADIUS + out))
            .into_any_element()
    }

    /// A minimized window's card, which DWM has no picture for: its program's icon in the
    /// middle of the box.
    fn stand_in(&self, at: usize, cell: Rect) -> Option<AnyElement> {
        let shown = &self.windows[at];
        if !shown.minimized {
            return None;
        }
        let image = (shown.exe.as_ref())
            .and_then(|exe| self.programs.get(exe))
            .and_then(|program| program.icon.clone());
        Some(
            div()
                .absolute()
                .left(self.logical(cell.left))
                .top(self.logical(cell.top))
                .w(self.logical(cell.right - cell.left))
                .h(self.logical(cell.bottom - cell.top))
                .flex()
                .items_center()
                .justify_center()
                .children(image.map(|image| img(image).size(px(48.0))))
                .into_any_element(),
        )
    }

    /// The row under a card: its program's icon and name, its title, and on the chosen card a
    /// button that closes the window.
    fn label(&self, at: usize, cell: Rect, chosen: bool, cx: &mut Context<Self>) -> AnyElement {
        let shown = &self.windows[at];
        let program = shown.exe.as_ref().and_then(|exe| self.programs.get(exe));
        let name = program
            .map(|program| program.name.clone())
            .or_else(|| (shown.exe.as_deref()).map(super::stem));
        let side = px(18.0);
        let picture = match program.and_then(|program| program.icon.clone()) {
            Some(image) => img(image).size(side).into_any_element(),
            None => div()
                .size(side)
                .rounded(px(5.0))
                .bg(rgba(0xffffff1f))
                .into_any_element(),
        };
        let close = chosen.then(|| {
            div()
                .id(("close", at))
                .flex_none()
                .size(px(22.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0xffffff1a))
                .hover(|style| style.bg(rgba(0xff453ad0)))
                .child(icon(Icon::Close, 11.0, rgba(TEXT)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        view.close_window(at, cx);
                    }),
                )
        });
        let text = div()
            .flex_1()
            .min_w_0()
            .line_clamp(1)
            .text_ellipsis()
            .text_size(px(13.0))
            .text_color(rgba(DIM))
            .children(name.map(|name| {
                div()
                    .text_color(rgba(TEXT))
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{name} \u{b7} "))
            }))
            .child(shown.title.clone());
        div()
            .absolute()
            .left(self.logical(cell.left))
            .top(self.logical(cell.bottom))
            .w(self.logical(cell.right - cell.left))
            .h(self.logical(self.sizes.label))
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(2.0))
            .child(picture)
            .child(text)
            .children(close)
            .into_any_element()
    }

    /// A thin bar at the right edge saying how far down the grid the view is.
    fn scrollbar(&self, height: i32) -> Option<AnyElement> {
        let rows = self.grid.rows();
        if rows <= ROWS {
            return None;
        }
        let track = height - 2 * self.sizes.pad;
        let length = track * ROWS as i32 / rows as i32;
        let top = self.sizes.pad + track * self.grid.top() as i32 / rows as i32;
        Some(
            div()
                .absolute()
                .right(px(7.0))
                .top(self.logical(top))
                .w(px(4.0))
                .h(self.logical(length))
                .rounded_full()
                .bg(rgba(0xffffff59))
                .into_any_element(),
        )
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.closing {
            self.place_thumbnails();
        }
        let size = self
            .sizes
            .panel(self.grid.columns(), self.grid.rows_in_view());
        self.frame.sync(
            size.0 as f32 / self.scale,
            size.1 as f32 / self.scale,
            0.0,
            window.scale_factor(),
            false,
            cx,
        );
        let chosen = self.grid.chosen();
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
        let thumbnail = |at: usize| self.placed.get(&self.windows[at].id).copied();
        let holes: Vec<Rect> = cards.iter().filter_map(|&(at, ..)| thumbnail(at)).collect();
        let whole = Rect {
            left: 0,
            top: 0,
            right: size.0,
            bottom: size.1,
        };
        let height = size.1 as f32 / self.scale;
        let panel = self.pieces(
            whole,
            &holes,
            px(self.frame.float_radius(height)),
            |piece| {
                let (top, bottom) = (piece.top as f32, piece.bottom as f32);
                (self.frame).glaze(height, top / self.scale, bottom / self.scale)
            },
        );
        let surfaces: Vec<AnyElement> = (cards.iter())
            .flat_map(|&(at, card, _)| {
                let fill = if Some(at) == chosen { CHOSEN } else { CARD };
                let hole: Vec<Rect> = thumbnail(at).into_iter().collect();
                self.pieces(card, &hole, px(CARD_RADIUS), |_| rgba(fill).into())
            })
            .collect();
        let ring = (cards.iter())
            .find(|(at, ..)| Some(*at) == chosen)
            .map(|(_, card, _)| self.ring(*card));
        let stand_ins: Vec<AnyElement> = (cards.iter())
            .filter_map(|&(at, _, cell)| self.stand_in(at, cell))
            .collect();
        let labels: Vec<AnyElement> = (cards.iter())
            .map(|&(at, _, cell)| self.label(at, cell, Some(at) == chosen, cx))
            .collect();
        let rim = self.frame.rim((size.0 as f32 / self.scale, height));
        div()
            .id("switcher")
            .relative()
            .w(self.logical(size.0))
            .h(self.logical(size.1))
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::clicked))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::middle_clicked))
            .on_scroll(cx.listener(Self::scrolled))
            .children(panel)
            .children(surfaces)
            .children(ring)
            .children(stand_ins)
            .children(labels)
            .children(self.scrollbar(size.1))
            .children(rim)
    }
}
