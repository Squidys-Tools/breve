//! Pressing a switch: its knob melts into glass under the pointer, is dragged across or clicked
//! over, and springs home. Shared by every switch; what holds one steps it and draws it.

use gpui::{
    App, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Styled, Window, canvas,
};
use model::knob::{Drawn, Knob};

use crate::sheen::{SWITCH_KNOB, SWITCH_TRAVEL};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Flip {
    knob: Knob,
    on: bool,
}

impl Flip {
    /// A switch, `on` or not, pressed with the pointer at `x`.
    pub(crate) fn press(on: bool, x: Pixels) -> Self {
        let mut flip = Self {
            knob: Knob::new(share(on), SWITCH_TRAVEL, SWITCH_KNOB.0),
            on,
        };
        flip.press_again(x);
        flip
    }

    /// Pressed again, perhaps before it landed.
    pub(crate) fn press_again(&mut self, x: Pixels) {
        self.knob.press(x.into(), None);
    }

    pub(crate) fn drag(&mut self, x: Pixels) {
        self.knob.drag(x.into());
    }

    /// The pointer let go: what a drag turned the switch to, if it did.
    pub(crate) fn let_go(&mut self) -> Option<bool> {
        if !self.knob.is_held() {
            return None;
        }
        let was = self.on;
        if self.knob.was_dragged() {
            self.on = self.knob.place() >= 0.5;
        }
        self.knob.release(share(self.on));
        (self.on != was).then_some(self.on)
    }

    /// Clicked: what it turns to, unless the click was the end of a drag.
    pub(crate) fn click(&mut self) -> Option<bool> {
        if self.knob.was_dragged() {
            return None;
        }
        self.on = !self.on;
        self.knob.release(share(self.on));
        Some(self.on)
    }

    pub(crate) fn is_on(&self) -> bool {
        self.on
    }

    pub(crate) fn is_held(&self) -> bool {
        self.knob.is_held()
    }

    pub(crate) fn step(&mut self, dt: f32) -> bool {
        self.knob.step(dt)
    }

    pub(crate) fn drawn(&self) -> Drawn {
        self.knob.drawn()
    }
}

fn share(on: bool) -> f32 {
    f32::from(u8::from(on))
}

/// Hears the pointer wherever it goes while a control is held: `moved` with its x, and `ended` when
/// the button is up again. For as long as the control is held, and not after.
pub(crate) fn pointer(
    moved: impl Fn(Pixels, &mut Window, &mut App) + 'static,
    ended: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            let up = ended.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                match event.pressed_button {
                    Some(MouseButton::Left) => moved(event.position.x, window, cx),
                    // The button went up where this window couldn't hear it.
                    Some(_) | None => ended(window, cx),
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase.bubble() && event.button == MouseButton::Left {
                    up(window, cx);
                }
            });
        },
    )
    .absolute()
    .size_0()
}
