//! The Cutout kit's card on the Kits page and its stage in the open notch: the picture on the
//! left, held to show the original, and the backdrops, the crop and Copy and Save beside it.

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, MouseUpEvent, Stateful, div,
    img, prelude::*, px, rgb, rgba,
};

use super::work::Deliver;
use super::{Look, State};
use crate::Island;
use crate::icons::{Icon, icon};
use crate::kits::{Card, Effect, Kit, Stage, keep_press, panel};
use model::cutout::Backdrop;

const PICTURE: (f32, f32) = (400.0, 300.0);
const SIDE: f32 = 176.0;
const PAD: f32 = 10.0;
const GAP: f32 = 12.0;
const RADIUS: f32 = 16.0;
const CARD_WIDTH: f32 = 184.0;
const SWATCH: f32 = 30.0;

impl Card for State {
    fn width(&self) -> f32 {
        CARD_WIDTH
    }

    fn render(&self, _visible: bool, cx: &mut Context<Island>) -> AnyElement {
        panel::panel()
            .id("cutout-card")
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .cursor_pointer()
            .hover(|card| card.bg(rgba(0x1c1c1ce6)))
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .on_click(cx.listener(|_, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                State::pick(cx);
            }))
            .child(
                div()
                    .size(px(40.0))
                    .rounded_full()
                    .bg(rgba(0xffffff14))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(Icon::RemoveBackground, 20.0, rgb(0xffffff))),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Remove background"),
            )
            .child(panel::label("Choose pictures"))
            .into_any_element()
    }
}

impl Stage for State {
    fn size(&self) -> (f32, f32) {
        (PICTURE.0 + GAP + SIDE + 2.0 * PAD, PICTURE.1 + 2.0 * PAD)
    }

    fn render(&self, cx: &mut Context<Island>) -> AnyElement {
        div()
            .size_full()
            .p(px(PAD))
            .flex()
            .gap(px(GAP))
            .text_color(rgba(0xf3f3f3ff))
            .child(self.picture(cx))
            .child(self.side(cx))
            .into_any_element()
    }
}

/// Runs `change` on the kit and redraws.
fn act(
    change: impl Fn(&mut State, &mut Context<Island>) -> Option<Effect> + 'static,
) -> impl Fn(&mut Island, &ClickEvent, &mut gpui::Window, &mut Context<Island>) + 'static {
    move |island, _, _, cx| {
        cx.stop_propagation();
        island.update_kit(cx, |cutout: &mut State, _, cx| {
            let effect = change(cutout, cx);
            cx.notify();
            effect
        });
    }
}

impl State {
    fn ready(&self) -> bool {
        match self.current().map(|p| &p.look) {
            Some(Look::Done(_)) => true,
            Some(Look::Waiting | Look::Getting(_) | Look::Cutting(_) | Look::Failed(_)) | None => {
                false
            }
        }
    }

    fn picture(&self, cx: &mut Context<Island>) -> Stateful<Div> {
        let ready = self.ready();
        let shown = match self.current().map(|p| &p.look) {
            Some(Look::Done(finished)) => {
                let image = if self.holding {
                    Some(&finished.original)
                } else {
                    finished.preview(self.backdrop)
                };
                let (w, h) = (finished.cut.width as f32, finished.cut.height as f32);
                let fit = (PICTURE.0 / w).min(PICTURE.1 / h);
                image
                    .map(|image| {
                        img(image.clone())
                            .w(px((w * fit).floor()))
                            .h(px((h * fit).floor()))
                            .rounded(px(RADIUS))
                            .into_any_element()
                    })
                    .unwrap_or_else(|| note("Couldn't draw it", None).into_any_element())
            }
            Some(Look::Waiting) => note("Waiting its turn", None).into_any_element(),
            Some(Look::Getting(f)) => {
                note("Getting the background model, once", Some(*f)).into_any_element()
            }
            Some(Look::Cutting(f)) => {
                let what = if *f < 0.9 {
                    "Finding the subject"
                } else {
                    "Refining the edges"
                };
                note(what, Some(*f)).into_any_element()
            }
            Some(Look::Failed(err)) => note(err.clone(), None).into_any_element(),
            None => div().into_any_element(),
        };
        let close = round_button("cutout-close", Icon::Close)
            .top(px(8.0))
            .right(px(8.0))
            .on_click(cx.listener(|island, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                island.update_kit(cx, |cutout: &mut State, _, cx| cutout.unstage(cx));
            }));
        let mut picture = div()
            .id("cutout-picture")
            .relative()
            .flex_none()
            .w(px(PICTURE.0))
            .h(px(PICTURE.1))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(RADIUS))
            .when(!ready, |picture| picture.bg(rgba(0x000000b3)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|island, event, window, cx| {
                    keep_press(island, event, window, cx);
                    island.update_kit(cx, |cutout: &mut State, _, cx| {
                        cutout.holding = true;
                        cx.notify();
                        None
                    });
                }),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(let_go))
            .on_mouse_up_out(MouseButton::Left, cx.listener(let_go))
            .child(shown)
            .child(close);
        if self.pictures.len() > 1 {
            picture = picture.child(self.pager(cx));
        }
        picture
    }

    /// "2 of 5" between arrows, along the picture's foot.
    fn pager(&self, cx: &mut Context<Island>) -> Div {
        let arrow = |id: &'static str, glyph: Icon, by: isize| {
            div()
                .id(id)
                .size(px(24.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|b| b.bg(rgba(0xffffff26)))
                .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
                .on_click(cx.listener(act(move |cutout, _| {
                    cutout.turn(by);
                    None
                })))
                .child(icon(glyph, 14.0, rgb(0xffffff)))
        };
        div()
            .absolute()
            .bottom(px(8.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(4.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(rgba(0x0000008c))
                    .text_size(px(11.0))
                    .child(arrow("cutout-back", Icon::ChevronLeft, -1))
                    .child(format!("{} of {}", self.at + 1, self.pictures.len()))
                    .child(arrow("cutout-next", Icon::ChevronRight, 1)),
            )
    }

    fn side(&self, cx: &mut Context<Island>) -> Div {
        let ready = self.ready();
        let detail = match self.current().map(|p| &p.look) {
            Some(Look::Done(finished)) => {
                format!("{} × {} px", finished.cut.width, finished.cut.height)
            }
            Some(Look::Waiting | Look::Getting(_) | Look::Cutting(_) | Look::Failed(_)) | None => {
                String::new()
            }
        };
        let name = (self.current())
            .and_then(|p| p.path.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let swatches: Vec<_> = Backdrop::ALL
            .iter()
            .map(|backdrop| {
                let backdrop = *backdrop;
                let chosen = backdrop == self.backdrop;
                swatch(backdrop)
                    .border_2()
                    .border_color(if chosen {
                        rgba(0xffffffff)
                    } else {
                        rgba(0xffffff26)
                    })
                    .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
                    .on_click(cx.listener(act(move |cutout, _| {
                        cutout.backdrop = backdrop;
                        cutout.said = None;
                        None
                    })))
            })
            .collect();
        let crop = div()
            .id("cutout-crop")
            .flex()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .on_click(cx.listener(act(|cutout, _| {
                cutout.crop = !cutout.crop;
                cutout.said = None;
                None
            })))
            .child(div().text_size(px(12.0)).child("Crop to subject"))
            .child(switch(self.crop));
        let buttons = div()
            .flex()
            .gap(px(6.0))
            .child(
                button("cutout-copy", "Copy", Icon::Copy, ready, cx).on_click(cx.listener(act(
                    |cutout, cx| {
                        cutout.deliver(Deliver::Copy, cx);
                        None
                    },
                ))),
            )
            .child(
                button("cutout-save", "Save", Icon::Download, ready, cx).on_click(cx.listener(
                    act(|cutout, cx| {
                        cutout.deliver(Deliver::Save, cx);
                        None
                    }),
                )),
            );
        let hint = match (&self.said, ready) {
            (Some(said), _) => said.clone(),
            (None, true) => "Hold the picture for the original".into(),
            (None, false) => "Runs on this PC: nothing is uploaded".into(),
        };
        div()
            .w(px(SIDE))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .pt(px(4.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(name),
                    )
                    .child(
                        div()
                            .h(px(14.0))
                            .text_size(px(11.0))
                            .text_color(rgba(0xffffff80))
                            .child(detail),
                    ),
            )
            .child(panel::label("BACKGROUND"))
            .child(div().flex().gap(px(8.0)).children(swatches))
            .child(div().pt(px(2.0)).child(crop))
            .child(div().flex_1())
            .child(buttons)
            .child(
                div()
                    .h(px(28.0))
                    .text_size(px(11.0))
                    .text_color(rgba(0xffffff99))
                    .child(hint),
            )
    }
}

fn let_go(island: &mut Island, _: &MouseUpEvent, _: &mut gpui::Window, cx: &mut Context<Island>) {
    island.update_kit(cx, |cutout: &mut State, _, cx| {
        if cutout.holding {
            cutout.holding = false;
            cx.notify();
        }
        None
    });
}

/// A line in the middle of the picture's place, with a bar under it while `progress` runs.
fn note(text: impl Into<gpui::SharedString>, progress: Option<f32>) -> Div {
    let mut note = div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .px(px(40.0))
        .child(icon(Icon::RemoveBackground, 28.0, rgba(0xffffff8c)))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgba(0xffffffb3))
                .text_center()
                .child(text.into()),
        );
    if let Some(f) = progress {
        note = note.child(
            div()
                .w(px(160.0))
                .h(px(4.0))
                .rounded_full()
                .bg(rgba(0xffffff1f))
                .child(
                    div()
                        .h_full()
                        .w(px(160.0 * f.clamp(0.0, 1.0)))
                        .rounded_full()
                        .bg(rgba(0xffffffd9)),
                ),
        );
    }
    note
}

/// What a backdrop looks like in its swatch.
fn swatch(backdrop: Backdrop) -> Stateful<Div> {
    let base = div()
        .id(backdrop.label())
        .size(px(SWATCH))
        .rounded_full()
        .overflow_hidden()
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center();
    match backdrop {
        Backdrop::Clear => base.bg(rgb(0x484848)).child(
            // Two grey quarters read as a checkerboard at this size.
            div().size_full().flex().flex_wrap().children(
                [0x343434, 0x5a5a5a, 0x5a5a5a, 0x343434].map(|c| {
                    div()
                        .w(px(SWATCH / 2.0 - 2.0))
                        .h(px(SWATCH / 2.0 - 2.0))
                        .bg(rgb(c))
                }),
            ),
        ),
        Backdrop::White => base.bg(rgb(0xffffff)),
        Backdrop::Black => base.bg(rgb(0x000000)),
        Backdrop::Blur => base
            .bg(rgba(0x8aa0b8ff))
            .child(div().size(px(12.0)).rounded_full().bg(rgba(0xffffffb3))),
    }
}

fn switch(on: bool) -> Div {
    div()
        .w(px(30.0))
        .h(px(18.0))
        .rounded_full()
        .p(px(2.0))
        .flex()
        .when(on, |s| s.justify_end())
        .bg(if on {
            rgba(0x3b82f6ff)
        } else {
            rgba(0xffffff2e)
        })
        .child(div().size(px(14.0)).rounded_full().bg(rgb(0xffffff)))
}

fn round_button(id: &'static str, glyph: Icon) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .size(px(26.0))
        .rounded_full()
        .bg(rgba(0x0000008c))
        .hover(|button| button.bg(rgba(0x000000cc)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph, 14.0, rgb(0xffffff)))
}

fn button(
    id: &'static str,
    label: &'static str,
    glyph: Icon,
    enabled: bool,
    cx: &mut Context<Island>,
) -> Stateful<Div> {
    let colour = if enabled {
        rgba(0xffffffff)
    } else {
        rgba(0xffffff59)
    };
    div()
        .id(id)
        .flex_1()
        .h(px(32.0))
        .rounded(px(10.0))
        .bg(rgba(0xffffff1a))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour)
        .when(enabled, |b| {
            b.cursor_pointer().hover(|b| b.bg(rgba(0xffffff33)))
        })
        .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
        .child(icon(glyph, 14.0, colour))
        .child(label)
}
