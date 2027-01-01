//! The Transform panel's controls, drawn after Droppy's: an option row (label left, control
//! right), a segmented control, a slider, a pop-up picker and a one-line text field.

use std::rc::Rc;

use crate::icons::{Icon, icon};
use crate::sheen;
use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, SharedString, Stateful, Window, div, prelude::*,
    px, rgb, rgba,
};

/// What is chosen, and the button that goes ahead: white with black on it, as the settings' pickers.
pub const CHOSEN: u32 = 0xffffff;
pub const INK: u32 = 0x000000;
const CHOSEN_HOVER: u32 = 0xffffffd9;
pub const BLUE: u32 = 0x0a84ff;
pub const DIM: u32 = 0xffffff8c;
/// Small text low in a panel, where the glass is clearest: grey there is lost over a white window.
pub const SOFT: u32 = 0xffffffcc;
/// A problem's badge: red text would be lost there too.
const RED: u32 = 0xff453a;
pub const FAINT: u32 = 0xffffff14;

/// One option: its label on the left and its control on the right.
pub fn row(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .min_h(px(30.0))
        .child(div().flex_none().child(label.into()))
        .child(control)
}

/// A muted line of help under the options.
pub fn note(text: impl Into<SharedString>) -> Div {
    div()
        .text_xs()
        .text_color(rgba(SOFT))
        .line_height(px(16.0))
        .child(text.into())
}

/// What went wrong.
pub fn problem(text: impl Into<SharedString>) -> Div {
    let badge = div()
        .flex_none()
        .size(px(16.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(rgb(RED))
        .child(icon(Icon::Close, 10.0, rgb(0xffffff)));
    div()
        .flex()
        .gap(px(8.0))
        .child(badge)
        .child(note(text).flex_1().min_w_0().text_color(rgb(0xffffff)))
}

/// macOS-style segmented control; `pick` hears the chosen index.
pub fn segmented(
    id: impl Into<ElementId>,
    choices: &[&'static str],
    at: usize,
    pick: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let pick = Rc::new(pick);
    sheen::face(div().id(id))
        .flex()
        .p(px(1.0))
        .gap(px(2.0))
        .rounded(px(7.0))
        .text_xs()
        .children(choices.iter().enumerate().map(|(i, &label)| {
            let pick = pick.clone();
            div()
                .id(i)
                .px(px(10.0))
                .py(px(3.0))
                .rounded(px(5.0))
                .when(i == at, |s| {
                    s.bg(rgb(CHOSEN))
                        .text_color(rgb(INK))
                        .font_weight(FontWeight::MEDIUM)
                })
                .when(i != at, |s| s.hover(|s| s.bg(rgba(0xffffff12))))
                .child(label)
                .on_click(move |_, window, cx| pick(i, window, cx))
        }))
}

/// A pop-up button: shows the current choice with up/down chevrons; `open` shows the menu.
pub fn picker(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    open: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .pl(px(10.0))
        .pr(px(6.0))
        .py(px(3.0))
        .rounded(px(6.0))
        .text_xs()
        .when(!enabled, |s| sheen::unlit(s).text_color(rgba(0xffffff59)))
        .when(enabled, |s| {
            sheen::button(s).on_click(move |_, window, cx| open(window, cx))
        })
        .child(label.into())
        .child(icon(
            Icon::Unfold,
            14.0,
            rgba(if enabled { 0xffffffff } else { 0xffffff59 }),
        ))
}

/// A one-line text field showing `text`, with a caret while `focused`. Typing reaches it
/// through the panel's key handler; a click focuses it.
pub fn field(
    id: impl Into<ElementId>,
    text: &str,
    placeholder: &'static str,
    focused: bool,
    width: f32,
) -> Stateful<Div> {
    let shown: AnyElement = if text.is_empty() && !focused {
        div()
            .text_color(rgba(0xffffff59))
            .child(placeholder)
            .into_any_element()
    } else {
        div()
            .child(SharedString::from(text.to_owned()))
            .into_any_element()
    };
    div()
        .id(id)
        .w(px(width))
        .flex()
        .items_center()
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(6.0))
        .bg(rgba(0x00000066))
        .border_1()
        .border_color(if focused { rgb(BLUE) } else { rgba(0xffffff1f) })
        .text_xs()
        .overflow_hidden()
        .child(shown)
        .when(focused, |s| {
            s.child(div().w(px(1.0)).h(px(13.0)).bg(rgb(0xffffff)))
        })
}

/// An action tile in the grid: a square-ish button with its glyph and the label under it.
pub fn tile(
    id: impl Into<ElementId>,
    glyph: Icon,
    label: &'static str,
    selected: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(80.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .child(
            div()
                .w_full()
                .h(px(44.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(10.0))
                .bg(if selected { rgb(CHOSEN) } else { rgba(FAINT) })
                .when(!selected, |s| s.hover(|s| s.bg(rgba(0xffffff24))))
                .child(icon(
                    glyph,
                    22.0,
                    rgb(if selected { INK } else { 0xffffff }),
                )),
        )
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(px(11.0))
                .line_height(px(14.0))
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .when(!selected, |s| s.text_color(rgba(0xffffffc7)))
                .child(label),
        )
}

/// The big button at the bottom, that goes ahead.
pub fn primary(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .h(px(36.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .font_weight(FontWeight::SEMIBOLD)
        .text_sm()
        .text_color(rgb(INK))
        .bg(rgb(CHOSEN))
        .when(!enabled, |s| s.opacity(0.4))
        .when(enabled, |s| {
            s.cursor_pointer().hover(|s| s.bg(rgba(CHOSEN_HOVER)))
        })
        .child(label.into())
}

/// How far something is, from 0 to 1, along a track `width` wide.
pub fn bar(done: f32, width: f32) -> Div {
    div().h(px(6.0)).rounded_full().bg(rgba(0xffffff40)).child(
        div()
            .h_full()
            .w(px(width * done.clamp(0.0, 1.0)))
            .rounded_full()
            .bg(rgb(CHOSEN)),
    )
}

/// A small text button.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(10.0))
        .py(px(3.0))
        .rounded_full()
        .text_xs()
        .map(sheen::button)
        .cursor_pointer()
        .child(label.into())
}
