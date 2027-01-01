//! The pointer, the wheel and the keyboard, from the compositor to Coffee.

use std::time::{Duration, Instant};

use smithay_client_toolkit::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers,
};
use smithay_client_toolkit::seat::pointer::{
    BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler,
};
use smithay_client_toolkit::shell::WaylandSurface;
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, QueueHandle};

use crate::desk;
use crate::exports::{self, Pointer};
use crate::keys;
use crate::window::Window;

/// Two presses are a double click if the second is this soon and this near.
const SOON: Duration = Duration::from_millis(400);
const NEAR: f32 = 5.0;

#[derive(Default)]
pub struct Presses {
    last: Option<(Instant, (f32, f32), u32)>,
    clicks: u32,
}

impl Presses {
    /// How many times in a row `button` has now been pressed here.
    fn count(&mut self, button: u32, at: (f32, f32)) -> u32 {
        let now = Instant::now();
        let again = self.last.is_some_and(|(then, was, with)| {
            let near = (at.0 - was.0).hypot(at.1 - was.1) <= NEAR;
            with == button && near && now.duration_since(then) <= SOON
        });
        self.clicks = if again { self.clicks + 1 } else { 1 };
        self.last = Some((now, at, button));
        self.clicks
    }
}

/// A button as a browser numbers it.
fn button(code: u32) -> Option<u32> {
    match code {
        BTN_LEFT => Some(0),
        BTN_MIDDLE => Some(1),
        BTN_RIGHT => Some(2),
        _ => None,
    }
}

impl PointerHandler for Window {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlPointer,
        events: &[PointerEvent],
    ) {
        let held = keys::bits(self.modifiers);
        for event in events {
            let at = (event.position.0 as f32, event.position.1 as f32);
            match event.kind {
                PointerEventKind::Enter { serial } => {
                    self.entered(serial);
                    exports::pointer(Pointer::Move, at, 0, 0, held);
                }
                PointerEventKind::Leave { .. } => {
                    exports::pointer(Pointer::Exit, at, 0, 0, held);
                }
                PointerEventKind::Motion { .. } => {
                    exports::pointer(Pointer::Move, at, 0, 0, held);
                }
                PointerEventKind::Press { button: code, .. } => {
                    if let Some(button) = button(code) {
                        let clicks = self.presses.count(button, at);
                        exports::pointer(Pointer::Down, at, button, clicks, held);
                    }
                }
                PointerEventKind::Release { button: code, .. } => {
                    if let Some(button) = button(code) {
                        exports::pointer(Pointer::Up, at, button, self.presses.clicks, held);
                    }
                }
                PointerEventKind::Axis {
                    horizontal,
                    vertical,
                    ..
                } => {
                    let (dx, dy) = (horizontal.absolute as f32, vertical.absolute as f32);
                    if dx != 0.0 || dy != 0.0 {
                        exports::wheel(at.0, at.1, dx, dy, held);
                    }
                }
            }
        }
    }
}

impl Window {
    pub fn key(&mut self, event: &KeyEvent, down: bool, repeat: bool) {
        let Some(name) = keys::name(event) else {
            return;
        };
        let typed = event
            .utf8
            .as_deref()
            .filter(|typed| !typed.contains(char::is_control));
        let edited = desk::with(|desk| {
            let editor = desk.editor.as_mut().filter(|_| down)?;
            editor.press(&name, typed, self.modifiers)
        });
        if let Some(holds) = edited {
            exports::edit(&holds);
        } else {
            exports::key(&name, down, repeat, keys::bits(self.modifiers));
        }
    }
}

impl KeyboardHandler for Window {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        surface: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        if surface == self.layer.wl_surface() {
            exports::focus(true);
        }
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        surface: &WlSurface,
        _: u32,
    ) {
        if surface == self.layer.wl_surface() {
            exports::focus(false);
        }
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(&event, true, false);
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(&event, true, true);
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(&event, false, false);
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.modifiers = modifiers;
    }
}
