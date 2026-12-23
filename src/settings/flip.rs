//! The page's switches: pressing one swells its knob into glass, and a click springs it across.

use gpui::prelude::*;
use gpui::{Context, Div, ElementId, MouseButton, MouseDownEvent, MouseUpEvent, Stateful, div};
use model::flip::Flip;

use super::controls::pressable;
use super::page::{Effect, State};
use crate::{Island, sheen};

/// The switch last pressed, by its row's id.
#[derive(Default)]
pub(super) struct Flips(Option<(ElementId, Flip)>);

impl Flips {
    pub(super) fn step(&mut self, dt: f32) -> bool {
        self.0.as_mut().is_some_and(|(_, flip)| flip.step(dt))
    }

    fn press(&mut self, id: ElementId, on: bool) {
        match &mut self.0 {
            Some((pressed, flip)) if *pressed == id && flip.is_on() == on => flip.press_again(),
            _ => self.0 = Some((id, Flip::press(on))),
        }
    }

    fn of(&mut self, id: &ElementId) -> Option<&mut Flip> {
        (self.0.as_mut()).and_then(|(pressed, flip)| (pressed == id).then_some(flip))
    }
}

impl State {
    /// Row `id`'s switch, `on` or not: mid-spring if it is the one last pressed.
    pub(super) fn switch(&self, id: impl Into<ElementId>, on: bool) -> Div {
        let id = id.into();
        match &self.flips.0 {
            Some((pressed, flip)) if *pressed == id && flip.is_on() == on => {
                sheen::switch(flip.at(), flip.swell())
            }
            Some(_) | None => sheen::switch(f32::from(u8::from(on)), 0.0),
        }
    }
}

/// A row, `id`, that flips its switch from `on` with `change`, wherever it is clicked.
pub(super) fn flippable(
    id: impl Into<ElementId>,
    on: bool,
    cx: &mut Context<Island>,
    change: impl Fn(&mut State) -> Option<Effect> + 'static,
) -> Stateful<Div> {
    let id = id.into();
    let (pressed, released) = (id.clone(), id.clone());
    pressable(div().id(id.clone()), cx, move |state| {
        if let Some(flip) = state.flips.of(&id) {
            flip.turn(!on);
        }
        change(state)
    })
    .on_mouse_down(
        MouseButton::Left,
        cx.listener(move |island, _: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            island.update_settings(cx, |state, _| {
                state.flips.press(pressed.clone(), on);
                Some(Effect::Redraw)
            });
        }),
    )
    .on_mouse_up_out(
        MouseButton::Left,
        cx.listener(move |island, _: &MouseUpEvent, _, cx| {
            island.update_settings(cx, |state, _| {
                let flip = state.flips.of(&released)?;
                flip.release();
                Some(Effect::Redraw)
            });
        }),
    )
}
