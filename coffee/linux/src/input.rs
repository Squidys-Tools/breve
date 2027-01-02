//! The pointer, the wheel and the keyboard, from the compositor to Coffee.

use std::time::{Duration, Instant};

use smithay_client_toolkit::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers,
};
use smithay_client_toolkit::seat::pointer::{
    BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler,
};
use smithay_client_toolkit::seat::relative_pointer::{RelativeMotionEvent, RelativePointerHandler};
use smithay_client_toolkit::reexports::protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_v1::ZwpRelativePointerV1;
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

/// Where the pointer is on Coffee's canvas.
#[derive(Default)]
pub struct Pointing {
    at: (f32, f32),
    /// It is followed by how far it goes, within these edges: left, top, right and bottom.
    within: Option<[f32; 4]>,
}

impl RelativePointerHandler for Window {
    fn relative_pointer_motion(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &ZwpRelativePointerV1,
        _: &WlPointer,
        event: RelativeMotionEvent,
    ) {
        if let Some([left, top, right, bottom]) = self.pointing.within {
            let (x, y) = self.pointing.at;
            let x = (x + event.delta.0 as f32).clamp(left, right);
            let y = (y + event.delta.1 as f32).clamp(top, bottom);
            self.pointing.at = (x, y);
            exports::pointer(Pointer::Move, (x, y), 0, 0, keys::bits(self.modifiers));
        }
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
            let Some(corner) = self.corner_of(&event.surface) else {
                continue;
            };
            let moved = match event.kind {
                PointerEventKind::Enter { .. } => true,
                PointerEventKind::Motion { .. } => self.pointing.within.is_none(),
                PointerEventKind::Leave { .. }
                | PointerEventKind::Press { .. }
                | PointerEventKind::Release { .. }
                | PointerEventKind::Axis { .. } => false,
            };
            if moved {
                let (x, y) = event.position;
                self.pointing.at = (corner.0 + x as f32, corner.1 + y as f32);
            }
            let at = self.pointing.at;
            match event.kind {
                PointerEventKind::Enter { serial } => {
                    self.entered(serial);
                    exports::pointer(Pointer::Move, at, 0, 0, held);
                }
                PointerEventKind::Leave { .. } => {
                    exports::pointer(Pointer::Exit, at, 0, 0, held);
                }
                PointerEventKind::Motion { .. } if !moved => {}
                PointerEventKind::Motion { .. } => {
                    exports::pointer(Pointer::Move, at, 0, 0, held);
                }
                PointerEventKind::Press { button: code, .. } => {
                    self.pointing.within = self.may_move(&event.surface);
                    if let Some(button) = button(code) {
                        let clicks = self.presses.count(button, at);
                        exports::pointer(Pointer::Down, at, button, clicks, held);
                    }
                }
                PointerEventKind::Release { button: code, .. } => {
                    self.pointing.within = None;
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
        if self.has_keys(surface) {
            exports::focus(true);
        }
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
    ) {
        exports::focus(false);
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
