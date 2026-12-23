//! The page's switches: a click anywhere on a row flips its switch, and a drag takes its knob
//! across.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{ClickEvent, Context, Div, ElementId, MouseButton, MouseDownEvent, Stateful, div};
use model::knob::Drawn;

use super::page::{Effect, State};
use crate::flip::{Flip, pointer};
use crate::{Island, sheen};

type Change = Rc<dyn Fn(&mut State) -> Option<Effect>>;

struct Pressed {
    row: ElementId,
    flip: Flip,
    change: Change,
}

/// The switch last pressed.
#[derive(Default)]
pub(super) struct Flips(Option<Pressed>);

impl Flips {
    pub(super) fn step(&mut self, dt: f32) -> bool {
        (self.0.as_mut()).is_some_and(|pressed| pressed.flip.step(dt))
    }

    fn of(&mut self, row: &ElementId) -> Option<&mut Pressed> {
        self.0.as_mut().filter(|pressed| pressed.row == *row)
    }
}

impl State {
    /// Row `id`'s switch, `on` or not: as it moves, if it is the one last pressed.
    pub(super) fn switch(&self, id: impl Into<ElementId>, on: bool) -> Div {
        let id = id.into();
        let moving = (self.flips.0.as_ref())
            .filter(|pressed| pressed.row == id && pressed.flip.is_on() == on);
        sheen::switch(moving.map_or_else(
            || Drawn::resting(f32::from(u8::from(on))),
            |pressed| pressed.flip.drawn(),
        ))
    }

    /// Follows the pointer for the switch it holds, if any.
    pub(super) fn held_switch(&self, cx: &mut Context<Island>) -> Option<impl IntoElement + use<>> {
        (self.flips.0.as_ref()).filter(|pressed| pressed.flip.is_held())?;
        let (moved, ended) = (cx.weak_entity(), cx.weak_entity());
        let update = |island: &gpui::WeakEntity<Island>,
                      cx: &mut gpui::App,
                      change: &dyn Fn(&mut State) -> Option<Effect>| {
            // The page may close under the pointer, and its island with it.
            island
                .update(cx, |island, cx| {
                    island.update_settings(cx, |state, _| change(state));
                })
                .ok();
        };
        Some(pointer(
            move |x, _, cx| {
                update(&moved, cx, &|state| {
                    state.flips.0.as_mut()?.flip.drag(x);
                    Some(Effect::Redraw)
                });
            },
            move |_, cx| {
                update(&ended, cx, &|state| {
                    let pressed = state.flips.0.as_mut()?;
                    pressed.flip.let_go()?;
                    let change = pressed.change.clone();
                    change(state)
                });
            },
        ))
    }
}

/// A row, `id`, that flips its switch from `on` with `change`.
pub(super) fn flippable(
    id: impl Into<ElementId>,
    on: bool,
    cx: &mut Context<Island>,
    change: impl Fn(&mut State) -> Option<Effect> + 'static,
) -> Stateful<Div> {
    let id = id.into();
    let pressed = id.clone();
    let change: Change = Rc::new(change);
    div()
        .id(id.clone())
        .cursor_pointer()
        .on_click(cx.listener({
            let change = change.clone();
            move |island, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                island.update_settings(cx, |state, _| {
                    if let Some(pressed) = state.flips.of(&id) {
                        pressed.flip.click()?;
                    }
                    change(state)
                });
            }
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |island, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let (row, change, x) = (pressed.clone(), change.clone(), event.position.x);
                island.update_settings(cx, |state, _| {
                    let flip = match state.flips.of(&row) {
                        Some(again) if again.flip.is_on() == on => {
                            let mut flip = again.flip;
                            flip.press_again(x);
                            flip
                        }
                        Some(_) | None => Flip::press(on, x),
                    };
                    state.flips.0 = Some(Pressed { row, flip, change });
                    Some(Effect::Redraw)
                });
            }),
        )
}
