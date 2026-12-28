//! The small controls breve is worked with: the band under a palette saying what its keys do, the
//! keys themselves, and round buttons. Each sits as far inside what holds it as its corner is
//! smaller, so the notch's corner, a button's end and a key's run parallel.

use gpui::{
    Div, ElementId, FontWeight, Rgba, SharedString, Stateful, Transformation, div, prelude::*, px,
    rgba, turns,
};

use crate::icons::{Icon, icon};
use crate::sheen;
use model::hotkey::Hotkey;
use model::notch::MAX_RADIUS;

/// The band's height, and how far its controls keep from the notch's edges.
pub(crate) const FOOTER: f32 = 48.0;
pub(crate) const EDGE: f32 = MAX_RADIUS - ACTION / 2.0;
const ACTION: f32 = 30.0;
const KEY: f32 = 20.0;
const KEY_GAP: f32 = 3.0;
const KEY_INSET: f32 = (ACTION - KEY) / 2.0;
/// A glyph's side in a key: its lines fall on whole pixels at 100%.
const GLYPH: f32 = 12.0;

const TEXT: u32 = 0xffffffeb;
const QUIET: u32 = 0xffffffa6;
const ICON: u32 = 0xffffffcc;
const KEY_TEXT: u32 = 0xffffffb8;
const KEY_FILL: u32 = 0xffffff1a;
/// A quiet action pointed at, and pressed.
const POINTED: u32 = 0xffffff1a;
const PRESSED: u32 = 0xffffff2e;
const TAG_EDGE: u32 = 0xffffff29;

/// One key, by its name; those Windows prints as a symbol are drawn, since no two fonts agree on
/// the characters for them.
pub(crate) fn key(name: impl Into<SharedString>) -> Div {
    let name = name.into();
    let symbol = |glyph| icon(glyph, GLYPH, rgba(KEY_TEXT));
    let glyph = match name.as_ref() {
        "Enter" => Some(symbol(Icon::Enter)),
        "Backspace" => Some(symbol(Icon::Backspace)),
        "Up" => {
            Some(symbol(Icon::ChevronDown).with_transformation(Transformation::rotate(turns(0.5))))
        }
        "Down" => Some(symbol(Icon::ChevronDown)),
        _ => None,
    };
    let cap = div()
        .h(px(KEY))
        .min_w(px(KEY))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(rgba(KEY_FILL))
        .text_size(px(11.0))
        // Segoe UI has no medium: Windows would draw it semibold, heavier than the words beside it.
        .font_weight(FontWeight::NORMAL)
        .text_color(rgba(KEY_TEXT));
    match glyph {
        Some(glyph) => cap.child(glyph),
        None if name.chars().count() == 1 => cap.child(name),
        None => cap.px(px(7.0)).child(name),
    }
}

/// Keys pressed together.
pub(crate) fn keys(names: impl IntoIterator<Item = impl Into<SharedString>>) -> Div {
    div()
        .flex()
        .flex_none()
        .gap(px(KEY_GAP))
        .children(names.into_iter().map(key))
}

/// The keys of a shortcut the user chose.
pub(crate) fn hotkey(chosen: Hotkey) -> Div {
    let names = chosen.to_string();
    keys(names.split('+').map(str::to_owned))
}

/// A shortcut where it is set: its keys, and round them a button when a press `changes` it.
pub(crate) fn shortcut(id: impl Into<ElementId>, chosen: Hotkey, changes: bool) -> Stateful<Div> {
    let shown = div().id(id).flex_none().child(hotkey(chosen));
    match changes {
        true => sheen::button(shown).p(px(KEY_GAP)).rounded_full(),
        false => shown,
    }
}

/// Something typed to reach a thing, an alias or a keyword: outlined, where a key is filled.
pub(crate) fn tag(text: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .h(px(KEY))
        .px(px(8.0))
        .flex()
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(rgba(TAG_EDGE))
        .text_size(px(11.0))
        .text_color(rgba(QUIET))
        .child(text.into())
}

fn shape(
    id: &'static str,
    label: impl IntoElement,
    names: &[&'static str],
    usable: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(ACTION))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.0))
        .pl(px(12.0))
        .pr(px(KEY_INSET))
        .rounded_full()
        .text_size(px(13.0))
        .when(!usable, |action| action.opacity(0.4))
        .child(label)
        .child(keys(names.iter().copied()))
}

/// What Enter does: the one action of a footer that is a button at rest.
pub(crate) fn main_action(
    id: &'static str,
    label: impl IntoElement,
    names: &[&'static str],
    usable: bool,
) -> Stateful<Div> {
    shape(id, label, names, usable)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgba(TEXT))
        .map(|action| match usable {
            true => sheen::button(action),
            false => sheen::unlit(action),
        })
}

/// What another key does: words until it is pointed at.
pub(crate) fn action(
    id: &'static str,
    label: impl IntoElement,
    names: &[&'static str],
    usable: bool,
) -> Stateful<Div> {
    shape(id, label, names, usable)
        .text_color(rgba(QUIET))
        .when(usable, |action| {
            action
                .hover(|action| action.bg(rgba(POINTED)).text_color(rgba(TEXT)))
                .active(|action| action.bg(rgba(PRESSED)))
        })
}

/// An action whose panel is open.
pub(crate) fn held(action: Stateful<Div>) -> Stateful<Div> {
    action.bg(rgba(PRESSED)).text_color(rgba(TEXT))
}

/// The band along a palette's bottom: `left` says what there is to say, `actions` what can be done.
pub(crate) fn footer(
    left: impl IntoElement,
    actions: impl IntoIterator<Item = Stateful<Div>>,
) -> Div {
    div()
        .w_full()
        .h(px(FOOTER))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(EDGE))
        .child(div().flex_1().min_w_0().child(left))
        .children(actions)
}

/// What a footer says, in line with the rows' pictures over it.
pub(crate) fn note(text: impl Into<SharedString>) -> Div {
    div()
        .pl(px(11.0))
        .truncate()
        .text_size(px(13.0))
        .text_color(rgba(QUIET))
        .child(text.into())
}

/// A round button of `side` with nothing but its icon.
pub(crate) fn round(id: impl Into<ElementId>, glyph: Icon, side: f32) -> Stateful<Div> {
    // An even side keeps the icon on whole pixels in an even button.
    round_in(id, glyph, side, (side / 4.0).round() * 2.0, rgba(ICON))
}

/// A round button with its icon `glyph_side` square, in `color`.
pub(crate) fn round_in(
    id: impl Into<ElementId>,
    glyph: Icon,
    side: f32,
    glyph_side: f32,
    color: Rgba,
) -> Stateful<Div> {
    sheen::button(div().id(id))
        .size(px(side))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .child(icon(glyph, glyph_side, color))
}

/// A button of a word or two.
pub(crate) fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    sheen::button(div().id(id))
        .h(px(ACTION))
        .flex_none()
        .flex()
        .items_center()
        .px(px(14.0))
        .rounded_full()
        .text_size(px(13.0))
        .text_color(rgba(TEXT))
        .child(label.into())
}
