//! A panel of glass standing in the screen's bottom-right corner: Transform, and LocalSend's two. It
//! has the notch's glass and its motion turned over (`model::rise`): it comes up out of its bottom
//! edge and slides back down through it. Its window is larger than it and keeps still meanwhile, so
//! its top and bottom never move a frame apart; the region keeps the rest of it click-through.

use std::time::Instant;

use gpui::{App, Context, Div, Render, Task, Window, WindowHandle, canvas, div, prelude::*, px};
use gpui_glass::{Bar, DesktopGlass, Outline};

use super::{Frame, Popup, Shape, open_window};
use crate::config;
use crate::log::LogErr;
use crate::os::{self, HWND};
use model::float::Rect;
use model::notch::{MAX_RADIUS, SETTLE};
use model::rise::{Body, Holds, ROOM, Rise, SIDE};

/// From the work area's edges, logical pixels.
pub(crate) const MARGIN: f32 = 16.0;

/// A window that shows a [`Corner`].
pub(crate) trait Cornered: Render + Sized {
    fn corner(&mut self) -> &mut Corner;

    /// How much taller than at first the panel can get below its top: it opens that much higher.
    fn room_to_grow(&self) -> f32 {
        0.0
    }
}

/// What [`open`] makes.
pub(crate) struct Stand {
    pub title: &'static str,
    /// Logical pixels: its width, and the height its window starts with room for.
    pub width: f32,
    pub tallest: f32,
    pub holds: Holds,
    /// Takes the keyboard, or never does.
    pub activate: bool,
}

/// A window's origin and size, and the panel in it: physical pixels.
type Applied = ((i32, i32), (i32, i32), Option<(i32, i32, i32, i32)>);

pub(crate) struct Corner {
    hwnd: Option<HWND>,
    frame: Frame,
    rise: Rise,
    holds: Holds,
    width: f32,
    scale: f32,
    /// Its window's top left, physical screen pixels.
    origin: (i32, i32),
    /// It has been measured, and put in its corner.
    placed: bool,
    applied: Option<Applied>,
    /// The panel as drawn this frame, and a frame ago.
    body: Body,
    was: Body,
    last_frame: Option<Instant>,
}

/// Open a panel in the corner of the monitor under the cursor. `build` makes its view.
pub(crate) fn open<V: Cornered + 'static>(
    cx: &mut App,
    stand: Stand,
    build: impl FnOnce(Corner, &mut Window, &mut Context<V>) -> V + 'static,
) -> Option<Task<gpui::Result<WindowHandle<V>>>> {
    let Stand {
        title,
        width,
        tallest,
        holds,
        activate,
    } = stand;
    let (_, work, scale) = os::cursor_monitor()?;
    let rise = Rise::new(width, tallest, holds);
    let origin = standing(work, scale, rise.window(), 0.0);
    let popup = Popup {
        title,
        origin,
        size: rise.window(),
        scale,
        activate,
        shape: Shape::Corner,
    };
    let previous = os::foreground_window();
    Some(open_window(cx, popup, move |hwnd, frame, window, cx| {
        // Moved by its handle: its glass goes with it.
        cx.observe_window_bounds(window, |panel: &mut V, _, cx| panel.corner().moved(cx))
            .detach();
        if activate {
            if let Some(hwnd) = hwnd {
                os::raise(hwnd);
            }
        } else {
            let previous = previous.0 as usize;
            cx.defer(move |_| os::restore_foreground(HWND(previous as *mut _)));
        }
        let corner = Corner {
            hwnd,
            frame,
            rise,
            holds,
            width,
            scale,
            origin,
            placed: false,
            applied: None,
            body: Body::default(),
            was: Body::default(),
            last_frame: None,
        };
        build(corner, window, cx)
    }))
}

/// Where a window of `size` has its panel in `work`'s corner, `above` it.
fn standing(work: Rect, scale: f32, size: (f32, f32), above: f32) -> (i32, i32) {
    let px = |v: f32| (v * scale).round() as i32;
    (
        work.right - px(MARGIN - SIDE) - px(size.0),
        work.bottom - px(MARGIN + above) - px(size.1),
    )
}

impl Corner {
    /// On its way out: it takes no more clicks or keys.
    pub(crate) fn is_leaving(&self) -> bool {
        self.rise.is_leaving()
    }

    /// Slide out; the window goes once the panel has.
    pub(crate) fn leave<V: 'static>(&mut self, cx: &mut Context<V>) {
        self.rise.leave();
        cx.notify();
    }

    /// The panel where it stands, physical screen pixels.
    pub(crate) fn rect(&self) -> Rect {
        let (_, tall) = self.rise.window();
        let px = |v: f32| (v * self.scale).round() as i32;
        let (left, bottom) = (self.origin.0 + px(SIDE), self.origin.1 + px(tall));
        Rect {
            left,
            top: bottom - px(tall - ROOM),
            right: left + px(self.width),
            bottom,
        }
    }

    /// Its window is hidden for a while: let go of the glass, and come up again when it shows.
    pub(crate) fn step_aside(&mut self, cx: &mut App) {
        self.rise.restart();
        self.last_frame = None;
        self.sync(Body::default(), cx);
    }

    /// The window was moved by the system, its header dragged: the glass shows what is behind it now.
    /// Only a move counts, at the size last asked for, as in [`Frame::follow_window`].
    fn moved(&mut self, cx: &mut App) {
        let (Some(rect), Some((origin, size, _))) =
            (self.hwnd.and_then(os::window_rect), self.applied)
        else {
            return;
        };
        let at = (rect.left, rect.top);
        if (rect.right - rect.left, rect.bottom - rect.top) == size && at != origin {
            self.origin = at;
            self.sync(self.body, cx);
        }
    }

    /// Advance the panel, and close its window once it has left.
    fn step<V: 'static>(&mut self, window: &mut Window, cx: &mut Context<V>) {
        let now = Instant::now();
        let dt = (self.last_frame).map_or(1.0 / 120.0, |last| {
            now.duration_since(last).as_secs_f32() / config::get().slow_motion
        });
        let moving = self.rise.step(dt);
        self.last_frame = moving.then_some(now);
        if self.rise.is_gone() {
            // Not from inside the draw: the window is gone once this update ends.
            cx.spawn_in(window, async move |_, cx| {
                cx.update(|window, _| window.remove_window()).log_err();
            })
            .detach();
            return;
        }
        // The measure is taken up by the frame after the first.
        if moving || !self.placed {
            window.request_animation_frame();
        }
        // Dragged to a display of another scale. Wayland says a new window's only once it is on
        // screen: until then the display's own is right.
        if window.scale_factor() != self.scale
            && self
                .monitor()
                .is_some_and(|(_, scale)| scale == window.scale_factor())
            && let Some(rect) = self.hwnd.and_then(os::window_rect)
        {
            self.scale = window.scale_factor();
            self.origin = (rect.left, rect.top);
            self.applied = None;
        }
        self.was = std::mem::replace(&mut self.body, self.rise.body());
        self.sync(self.body, cx);
    }

    /// The work area and scale of the monitor under the panel's top: dragged high, the clear room over
    /// it is on the one above.
    fn monitor(&self) -> Option<(Rect, f32)> {
        let rect = self.rect();
        os::monitor_at(((rect.left + rect.right) / 2, rect.top))
    }

    /// The panel as tall as its content, measured after layout (see [`draw`]).
    fn fit(&mut self, wanted: f32, above: f32) -> bool {
        let (_, had) = self.rise.window();
        // Whole pixels, or its bottom edge is a blur of two.
        if !self.rise.fit((wanted * self.scale).round() / self.scale) {
            return false;
        }
        let (_, tall) = self.rise.window();
        let px = |v: f32| (v * self.scale).round() as i32;
        let work = self.monitor().map(|(work, _)| work);
        if !std::mem::replace(&mut self.placed, true) {
            if let Some(work) = work {
                self.origin = standing(work, self.scale, self.rise.window(), above);
            }
        } else if self.holds == Holds::Bottom {
            self.origin.1 += px(had) - px(tall);
        } else if let Some(work) = work {
            // Up only if it would run off the work area.
            self.origin.1 = self.origin.1.min(work.bottom - px(tall));
        }
        true
    }

    /// Give the window, its region and its glass their place and shape, around `body`. From a
    /// foreground task, as [`Frame::sync`] does.
    fn sync(&mut self, body: Body, cx: &mut App) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        let scale = self.scale;
        let px = |v: f32| (v * scale).round() as i32;
        let (width, height) = self.rise.window();
        let (origin, size) = (self.origin, (px(width), px(height)));
        let shown = (body.height >= 1.0).then(|| {
            let (left, top) = (px(body.left), px(body.top));
            let (right, bottom) = (px(body.left + body.width), px(body.top + body.height));
            (left, top, right - left, bottom - top)
        });
        let applied = (origin, size, shown);
        if self.applied == Some(applied) {
            return;
        }
        let appearing = self.applied.is_none();
        self.applied = Some(applied);
        let radius = corners(body) * scale;
        let clip = match shown {
            Some((left, top, width, height)) => os::Clip::Rounded {
                left,
                top,
                width,
                height,
                radius: radius.round() as i32,
            },
            None => os::Clip::Nothing,
        };
        let frame = &mut self.frame;
        let blur = frame.look().backdrop().is_some();
        let backdrop = frame.backdrop.as_ref().filter(|_| blur);
        frame.lensed = backdrop.is_some_and(DesktopGlass::has_lens);
        frame.bare = backdrop.is_none_or(|backdrop| backdrop.is_bare(true));
        // No blur shows as a glass of no height.
        let outline = shown
            .filter(|_| blur)
            .map_or(Outline::default(), |_| Outline {
                x: body.left * scale,
                y: body.top * scale,
                width: body.width * scale,
                height: body.height * scale,
                radius,
            });
        let shape = self.frame.backdrop.as_ref().map(DesktopGlass::shape);
        cx.spawn(async move |_| {
            // The lens reads the screen as it opens: before the panel is over it.
            if let Some(shape) = &shape {
                shape.set(origin, size, scale, outline, Bar::default(), true);
            }
            os::move_window(hwnd, origin.0, origin.1, size.0, size.1, appearing);
            os::set_clip(hwnd, clip);
            if let Some(shape) = &shape {
                shape.restack();
            }
        })
        .detach();
    }
}

/// The corners of a panel: the notch's, smaller while it is short.
fn corners(body: Body) -> f32 {
    MAX_RADIUS.min(body.height / 2.0)
}

/// The panel this frame, holding `content`, which is laid out at its full size and measured.
pub(crate) fn draw<V: Cornered + 'static>(
    panel: &mut V,
    content: Div,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Div {
    panel.corner().step(window, cx);
    let this = cx.entity().downgrade();
    let measure = canvas(
        move |bounds, window, _| {
            let height = f32::from(bounds.size.height);
            window.on_next_frame(move |_, cx| {
                this.update(cx, |panel, cx| {
                    let above = panel.room_to_grow();
                    if panel.corner().fit(height, above) {
                        cx.notify();
                    }
                })
                .ok();
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full();
    let corner = panel.corner();
    // Where the glass is a frame behind, so is what is drawn over it.
    let body = match gpui_glass::A_FRAME_BEHIND {
        true => corner.was,
        false => corner.body,
    };
    let (reach, radius) = (corner.rise.reach(), corners(body));
    let shown = corner.rise.shown();
    // Held to the panel's top, and risen the last of the way as it fades in.
    let page = div()
        .absolute()
        .top(px(SETTLE * (1.0 - shown)))
        .left(px((body.width - corner.width) / 2.0))
        .w(px(corner.width))
        .opacity(shown)
        .child(content.relative().child(measure));
    div().size_full().child(
        div()
            .absolute()
            .left(px(body.left))
            .top(px(body.top))
            .w(px(body.width))
            .h(px(body.height))
            .rounded(px(radius))
            .overflow_hidden()
            .bg(corner.frame.fill(body.height, reach))
            .child(page)
            .child((corner.frame).bottom_rim((body.width, body.height), radius, reach))
            // Over everything in it: a panel that leaves takes no more clicks.
            .when(corner.is_leaving(), |body| {
                body.child(div().absolute().size_full().occlude())
            }),
    )
}
