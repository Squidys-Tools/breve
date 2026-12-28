//! How tall the panel is, and where its window stands: as tall as what it shows, growing and
//! shrinking from the bottom.

use std::time::Instant;

use gpui::{AsyncApp, Context, Window};

use super::{MARGIN, Panel, RADIUS, WIDTH};
use crate::os::{self, HWND};
use model::spring::{Spring, SpringConfig};

/// The panel's region: its corners are see-through and click-through.
pub(super) fn rounded(width: i32, height: i32, scale: f32) -> os::Clip {
    os::Clip::Rounded {
        width,
        height,
        radius: (RADIUS * scale).round() as i32,
    }
}

impl Panel {
    /// Make the panel as tall as its content, measured after layout (see `view`). Its top stays, so
    /// what the pointer is over does too: an action's options come and go below it. The window is as
    /// tall as the panel is on the way, and only then no taller than it.
    pub(super) fn fit_height(&mut self, wanted: f32, window: &mut Window, cx: &mut Context<Self>) {
        if self.placed && (wanted - self.height.target).abs() < 0.5 {
            return;
        }
        if self.placed {
            self.height.set_target(wanted);
        } else {
            self.height = Spring::new(wanted, SpringConfig::FOLD);
        }
        self.size_window(wanted.max(self.height.value), window, cx);
        cx.notify();
    }

    /// Advance the panel's height; true while it moves.
    pub(super) fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let now = Instant::now();
        let dt = (self.last_frame).map_or(1.0 / 120.0, |last| (now - last).as_secs_f32());
        let moving = self.height.step(dt);
        self.last_frame = moving.then_some(now);
        let settled = self.height.target;
        if !moving && self.placed && self.window_height > settled {
            self.size_window(settled, window, cx);
        }
        moving
    }

    /// Make the window `height` tall from its top, moved up only if it would run off the work area.
    /// From a foreground task: a resize from `render` or a GPUI callback would re-enter GPUI.
    fn size_window(&mut self, height: f32, window: &Window, cx: &mut Context<Self>) {
        let first = !std::mem::replace(&mut self.placed, true);
        self.window_height = height;
        let Some(hwnd) = os::hwnd_of(window) else {
            return;
        };
        let scale = window.scale_factor();
        let px = |v: f32| (v * scale).round() as i32;
        let (w, h) = (px(WIDTH), px(height));
        let room = px(self.room_to_grow() + MARGIN);
        let raw = hwnd.0 as usize;
        cx.spawn(async move |_, _: &mut AsyncApp| {
            let hwnd = HWND(raw as *mut _);
            let Some(r) = os::window_rect(hwnd) else {
                return;
            };
            let bottom = os::monitor_at((r.left, r.top)).map(|(work, _)| work.bottom);
            let y = match bottom {
                Some(bottom) if first => bottom - room - h,
                Some(bottom) => r.top.min(bottom - h),
                None => r.top,
            };
            os::move_window(hwnd, r.left, y, w, h, false);
            os::set_clip(hwnd, rounded(w, h, scale));
        })
        .detach();
    }
}
