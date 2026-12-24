//! One of a few choices in a row, the chosen one under a white pill. Held, the pill is a drop of
//! glass over the labels that can be dragged to another choice.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, Div, ElementId, FontWeight, Glass, MouseButton, MouseDownEvent, Rgba, SharedString,
    TextRun, Window, div, prelude::*, px, rgb, rgba,
};
use model::knob::{Drawn, Knob};

use crate::flip::pointer;
use crate::sheen;

const TEXT: f32 = 11.0;
const HEIGHT: f32 = 20.0;
/// Beside a label, between two choices, and round them all.
const PAD: f32 = 8.0;
const GAP: f32 = 2.0;
const INSET: f32 = 2.0;
/// The drop widens by less than it grows taller, over its neighbours.
const WIDENS: f32 = 0.35;
const TALLER: f32 = 0.75;
const SQUEEZE: f32 = 0.14;
const INK: u32 = 0x000000;

type Choose = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub(crate) struct Picker {
    id: ElementId,
    labels: Vec<SharedString>,
    chosen: usize,
    choose: Choose,
}

/// A picker of `labels`; `choose` hears another one chosen.
pub(crate) fn picker(
    id: impl Into<ElementId>,
    labels: Vec<SharedString>,
    chosen: usize,
    choose: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Picker {
    Picker {
        id: id.into(),
        labels,
        chosen,
        choose: Rc::new(choose),
    }
}

struct Hold {
    knob: Knob,
    moving: Option<Instant>,
}

impl Hold {
    /// Step it, toward `place` if that was chosen elsewhere.
    fn step(&mut self, place: f32) -> bool {
        if !self.knob.is_held() && self.knob.place() != place {
            self.knob.release(place);
        }
        let now = Instant::now();
        let dt = (self.moving).map_or(1.0 / 60.0, |last| (now - last).as_secs_f32());
        self.moving = self.knob.step(dt).then_some(now);
        self.moving.is_some()
    }
}

/// Where each choice is, in logical pixels.
struct Slots(Vec<(f32, f32)>);

impl Slots {
    fn new(labels: &[SharedString], window: &Window) -> Self {
        let mut left = INSET;
        let slots = labels.iter().map(|label| {
            let width = measure(label, window) + 2.0 * PAD;
            let slot = (left, width);
            left += width + GAP;
            slot
        });
        Self(slots.collect())
    }

    fn width(&self) -> f32 {
        (self.0.last()).map_or(0.0, |(left, width)| left + width + INSET)
    }

    fn centre(&self, at: usize) -> f32 {
        self.0
            .get(at)
            .map_or(0.0, |(left, width)| left + width / 2.0)
    }

    fn travel(&self) -> f32 {
        self.centre(self.0.len().saturating_sub(1)) - self.centre(0)
    }

    /// How far choice `at` is from the first to the last, 0 to 1.
    fn place(&self, at: usize) -> f32 {
        (self.centre(at) - self.centre(0)) / self.travel().max(1.0)
    }

    fn nearest(&self, place: f32) -> usize {
        let off = |at: &usize| (self.place(*at) - place).abs();
        (0..self.0.len())
            .min_by(|one, other| off(one).total_cmp(&off(other)))
            .unwrap_or(0)
    }

    /// The pill's middle and width at `place`, between two choices' own.
    fn pill(&self, place: f32) -> (f32, f32) {
        let centre = self.centre(0) + self.travel() * place;
        let after = (1..self.0.len())
            .find(|&at| self.place(at) >= place)
            .unwrap_or(self.0.len().saturating_sub(1));
        let before = after.saturating_sub(1);
        let (from, to) = (self.place(before), self.place(after));
        let share = ((place - from) / (to - from).max(0.001)).clamp(0.0, 1.0);
        let width = |at: usize| self.0.get(at).map_or(0.0, |(_, width)| *width);
        (
            centre,
            width(before) + (width(after) - width(before)) * share,
        )
    }
}

/// `label`'s width in its heaviest weight, so nothing moves as it is chosen.
fn measure(label: &SharedString, window: &Window) -> f32 {
    let mut font = window.text_style().font();
    font.weight = FontWeight::SEMIBOLD;
    let run = TextRun {
        len: label.len(),
        font,
        color: rgb(INK).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = (window.text_system()).layout_line(label, px(TEXT), &[run], None);
    f32::from(line.width).ceil()
}

/// Every label in its slot, in `color`.
fn row(labels: &[SharedString], slots: &Slots, color: Rgba, weight: FontWeight) -> Div {
    let labels = labels.iter().zip(&slots.0).map(|(label, (left, width))| {
        div()
            .absolute()
            .left(px(*left))
            .w(px(*width))
            .h(px(HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .child(label.clone())
    });
    div()
        .absolute()
        .w(px(slots.width()))
        .h(px(HEIGHT))
        .text_color(color)
        .font_weight(weight)
        .children(labels)
}

impl RenderOnce for Picker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            labels,
            chosen,
            choose,
        } = self;
        let slots = Rc::new(Slots::new(&labels, window));
        let place = slots.place(chosen);
        let hold = window.use_keyed_state(id.clone(), cx, |_, _| Hold {
            knob: Knob::new(place, slots.travel(), HEIGHT * 2.0),
            moving: None,
        });
        let (drawn, held) = hold.update(cx, |hold, _| {
            if hold.step(place) {
                window.request_animation_frame();
            }
            (hold.knob.drawn(), hold.knob.is_held())
        });
        let pressed = (0..labels.len()).map(|at| {
            let (hold, place) = (hold.clone(), slots.place(at));
            let (left, width) = slots.0[at];
            div()
                .id(at)
                .absolute()
                .left(px(left))
                .w(px(width))
                .h_full()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    hold.update(cx, |hold, cx| {
                        hold.knob.press(event.position.x.into(), Some(place));
                        cx.notify();
                    });
                })
        });
        let let_go = Rc::new({
            let (hold, slots) = (hold.clone(), slots.clone());
            move |window: &mut Window, cx: &mut App| {
                let to = hold.update(cx, |hold, cx| {
                    if !hold.knob.is_held() {
                        return None;
                    }
                    let to = slots.nearest(hold.knob.place());
                    hold.knob.release(slots.place(to));
                    cx.notify();
                    Some(to)
                });
                if let Some(to) = to.filter(|to| *to != chosen) {
                    choose(to, window, cx);
                }
            }
        });
        sheen::face(div())
            .id(id)
            .relative()
            .flex_none()
            .w(px(slots.width()))
            .h(px(HEIGHT))
            .rounded_full()
            .text_size(px(TEXT))
            .child(row(&labels, &slots, rgb(0xffffff), FontWeight::NORMAL))
            .child(pill(&labels, &slots, drawn))
            .children(pressed)
            // A click so quick that no frame came between its press and its end.
            .on_mouse_up(MouseButton::Left, {
                let let_go = let_go.clone();
                move |_, window, cx| let_go(window, cx)
            })
            .when(held, |picker| {
                picker.child(pointer(
                    move |x, _, cx| {
                        hold.update(cx, |hold, cx| {
                            hold.knob.drag(x.into());
                            cx.notify();
                        });
                    },
                    move |window, cx| let_go(window, cx),
                ))
            })
    }
}

/// The pill over the labels, with its own in black, and the drop of glass it melts into.
fn pill(labels: &[SharedString], slots: &Slots, drawn: Drawn) -> Div {
    let (centre, slot) = slots.pill(drawn.at);
    let width = slot * (1.0 + (drawn.width - 1.0) * WIDENS);
    let rest = HEIGHT - 2.0 * INSET;
    let height = rest * (1.0 + (drawn.height - 1.0) * TALLER);
    let (left, top) = (centre - width / 2.0, (HEIGHT - height) / 2.0);
    let solid = 1.0 - drawn.glass;
    let face = (solid > 0.0).then(|| {
        let lit = row(labels, slots, rgb(INK), FontWeight::SEMIBOLD);
        sheen::chosen(div())
            .absolute()
            .size_full()
            .rounded_full()
            .overflow_hidden()
            .opacity(solid)
            .child(lit.left(px(-left)).top(px(-top)))
    });
    let glass = (drawn.glass > 0.0).then(|| {
        (Glass::default().tint(rgba(sheen::LENS)).squeeze(SQUEEZE))
            .opacity(sheen::fade_in(drawn.glass))
    });
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width))
        .h(px(height))
        .children(face)
        .children(glass)
}
