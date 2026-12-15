//! The Magnify kit, after Droppy's: a round glass that shows what is under the pointer,
//! larger. Alt+Shift+M (or the tray icon's menu) reads the screen once and lays it still under a
//! window that covers the display, with the glass following the pointer; the wheel zooms, Control
//! and the wheel resizes, and a click or Esc puts it away. The rules are in `model::magnify`.
//! It has no card: the shortcut and the menu line are all of it, and nothing runs while it is off.

mod view;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Context, WindowHandle, point, px};

use super::{Effect, Kit, MenuItem};
use crate::icons::Icon;
use crate::kit_shortcut::KitShortcut;
use crate::log::LogErr;
use crate::os::hotkey::Slot;
use crate::{Island, log, os};
use model::hotkey::MAGNIFY_DEFAULT;
use model::magnify::Lens;
use view::View;

pub(crate) static SHORTCUT: KitShortcut =
    KitShortcut::new(Slot::Magnify, "MagnifyShortcut", MAGNIFY_DEFAULT, || {
        SHORTCUT.press()
    });

/// Its line in the tray icon's menu.
const MENU: &str = "&Magnify the screen";

#[derive(Default)]
pub struct State {
    /// Zoom and size, kept between one use and the next.
    lens: Rc<Cell<Lens>>,
    open: Option<WindowHandle<View>>,
    listening: bool,
}

impl Kit for State {
    fn launched(&mut self, cx: &mut Context<Island>) {
        self.listen(cx);
    }

    fn switched_on(&mut self, cx: &mut Context<Island>) {
        self.listen(cx);
    }

    fn switched_off(&mut self, cx: &mut Context<Island>) {
        SHORTCUT.deactivate();
        self.listening = false;
        self.close(cx);
    }

    fn menu(&self) -> Vec<MenuItem> {
        vec![MenuItem {
            label: MENU,
            icon: Icon::Search,
            action: 1,
        }]
    }

    fn chosen(&mut self, _action: u8, cx: &mut Context<Island>) -> Option<Effect> {
        self.toggle(cx);
        None
    }
}

impl State {
    /// Register the shortcut; each press reaches the kit on the UI thread.
    fn listen(&mut self, cx: &mut Context<Island>) {
        if self.listening {
            return;
        }
        self.listening = true;
        let presses = SHORTCUT.activate();
        cx.spawn(async move |this, cx| {
            while presses.recv().await.is_ok() {
                let alive = this.update(cx, |island, cx| {
                    island.update_kit(cx, |magnify: &mut State, _, cx| {
                        magnify.toggle(cx);
                        None
                    });
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Put the glass up, or away if it is up.
    pub(crate) fn toggle(&mut self, cx: &mut Context<Island>) {
        if self.close(cx) {
            return;
        }
        let displays = crate::veil::displays(cx);
        let cursor = os::cursor_monitor().map(|(at, _, _)| at);
        let inside = |area: &model::float::Rect, at: (i32, i32)| {
            (area.left..area.right).contains(&at.0) && (area.top..area.bottom).contains(&at.1)
        };
        let Some(display) = (displays.iter().copied())
            .find(|(_, area, _)| cursor.is_some_and(|at| inside(area, at)))
            .or_else(|| displays.first().copied())
        else {
            return;
        };
        let (_, area, scale) = display;
        let at = cursor.unwrap_or(((area.left + area.right) / 2, (area.top + area.bottom) / 2));
        let edge = self.lens.get().diameter() / 2.0;
        let start = point(
            px(((at.0 - area.left) as f32 / scale).max(edge)),
            px(((at.1 - area.top) as f32 / scale).max(edge)),
        );
        // Before the glass's window is up, so the picture has nothing of ours in it.
        let shot = match os::screen::read(area) {
            Ok(shot) => shot,
            Err(err) => {
                log(&format!("magnify can't read the screen: {err}"));
                return;
            }
        };
        let lens = Rc::clone(&self.lens);
        let opening = crate::veil::open(cx, display, true, move |window, cx| {
            View::new(shot, scale, start, lens, window, cx)
        });
        cx.spawn(async move |this, cx| {
            let Some(handle) = opening.await.log_err() else {
                return;
            };
            this.update(cx, |island, cx| {
                island.update_kit(cx, |magnify: &mut State, _, _| {
                    magnify.open = Some(handle);
                    None
                });
            })
            .ok();
        })
        .detach();
    }

    /// Close the glass's window if it is open; whether there was one.
    fn close(&mut self, cx: &mut Context<Island>) -> bool {
        let Some(handle) = self.open.take() else {
            return false;
        };
        // A click or Esc closes the window itself: then there is nothing left to close.
        handle
            .update(cx, |_, window, _| window.remove_window())
            .is_ok()
    }
}
