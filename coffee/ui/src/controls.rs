//! The controls a panel's options are made of. Each is given what to do when it is used.

use coffee::*;

use crate::style::*;
use crate::{Icon, icon};

/// What is chosen, and the button that goes ahead, are white with black on them.
pub const ON_WHITE: Color = Color::BLACK;
const WELL: Color = rgba(0x00000066);
const EDGE: Color = rgba(0xffffff1f);

/// Every choice side by side, the chosen one lit. `key` keeps the light's motion.
pub fn segments<V: 'static>(
    labels: &[&str],
    at: usize,
    pick: impl Fn(&mut V, usize, &mut Cx) + Clone + 'static,
) -> Node {
    row()
        .p(1)
        .gap(2)
        .rounded(8)
        .bg(FACE)
        .children(labels.iter().enumerate().map(|(index, label)| {
            let pick = pick.clone();
            let chosen = index == at;
            let words = text(label)
                .size(BODY)
                .weight(if chosen { 600 } else { 400 })
                .color(if chosen { ON_WHITE } else { INK });
            row()
                .h(22)
                .px(10)
                .items_center()
                .rounded(7)
                .cursor(Cursor::Pointer)
                .ax_selected(chosen)
                .label(label)
                .when(chosen, |n| n.bg(INK))
                .when(!chosen, |n| n.hover(|n| n.bg(FACE)))
                .child(words)
                .on_click(move |this: &mut V, _, cx| pick(this, index, cx))
        }))
}

/// The one chosen of a list, which a click opens.
pub fn menu_button(label: &str, open: bool) -> Node {
    button(
        row()
            .gap(6)
            .items_center()
            .child(text(label).size(BODY).color(INK))
            .child(icon(Icon::Unfold, 13.0, INK)),
    )
    .h(24)
    .shrink(0.0)
    .pl(10)
    .pr(6)
    .items_center()
    .rounded(7)
    .bg(if open { LIT } else { FACE })
    .hover(|n| n.bg(LIT))
    .active(|n| n.bg(PRESSED))
}

/// The height of a list of `count`, and of one line of it.
pub const CHOICE: f32 = 26.0;
const LIST_PAD: f32 = 5.0;

pub fn list_height(count: usize) -> f32 {
    count as f32 * CHOICE + 2.0 * LIST_PAD
}

/// What a list or a menu stands on.
pub fn sheet() -> Node {
    col()
        .p(LIST_PAD)
        .rounded(13)
        .opaque()
        .bg(rgba(0x1c1c1ef7))
        .border(1, EDGE)
        .shadow(Shadow::FLOAT)
}

/// The list itself.
pub fn list<V: 'static>(
    labels: &[&str],
    at: usize,
    pick: impl Fn(&mut V, usize, &mut Cx) + Clone + 'static,
) -> Node {
    let lines = labels.iter().enumerate().map(|(index, label)| {
        let pick = pick.clone();
        let tick = match index == at {
            true => icon(Icon::Tick, 12.0, INK),
            false => stack().w(12),
        };
        row()
            .h(CHOICE)
            .shrink(0.0)
            .pl(8)
            .pr(14)
            .gap(6)
            .items_center()
            .rounded(8)
            .cursor(Cursor::Pointer)
            .ax_selected(index == at)
            .label(label)
            .hover(|n| n.bg(SELECTED))
            .child(tick)
            .child(text(label).size(BODY).color(INK))
            .on_click(move |this: &mut V, _, cx| pick(this, index, cx))
    });
    sheet().children(lines)
}

/// A track with a knob on it at `share` of its width.
pub fn slider<V: 'static>(
    key: &str,
    width: f32,
    share: f32,
    slide: impl Fn(&mut V, f32, &mut Cx) + 'static,
) -> Node {
    const KNOB: f32 = 14.0;
    const TRACK: f32 = 5.0;
    let room = width - KNOB;
    let at = room * share.clamp(0.0, 1.0);
    let track = |wide: f32, color| {
        stack()
            .absolute()
            .left(0)
            .top((24.0 - TRACK) / 2.0)
            .w(wide)
            .h(TRACK)
            .rounded_full()
            .bg(color)
    };
    let knob = stack()
        .absolute()
        .left(at)
        .top((24.0 - KNOB) / 2.0)
        .w(KNOB)
        .h(KNOB)
        .rounded_full()
        .bg(INK)
        .shadow(Shadow::SMALL);
    stack()
        .key(key)
        .w(width)
        .h(24)
        .cursor(Cursor::Pointer)
        .ax(Role::Slider)
        .ax_value(share)
        .child(track(width, LIT))
        .child(track(at + KNOB / 2.0, BLUE))
        .child(knob)
        .on_drag(move |this: &mut V, e, cx| {
            slide(this, ((e.pos.x - KNOB / 2.0) / room).clamp(0.0, 1.0), cx)
        })
}

/// A line to type in, in a well of its own.
pub fn well(field: Node, width: f32) -> Node {
    row()
        .w(width)
        .h(24)
        .px(8)
        .items_center()
        .rounded(7)
        .bg(WELL)
        .border(1, EDGE)
        .child(field.size(BODY).caret_color(INK).color(INK).grow())
}

/// The wide button that goes ahead.
pub fn go(label: &str, ready: bool) -> Node {
    row()
        .w_full()
        .h(36)
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(INK)
        .label(label)
        .ax(Role::Button)
        .ax_enabled(ready)
        .opacity(if ready { 1.0 } else { 0.4 })
        .when(ready, |n| {
            n.cursor(Cursor::Pointer)
                .hover(|n| n.bg(rgba(0xffffffd9)))
                .active(|n| n.bg(rgba(0xffffffb3)))
        })
        .child(text(label).size(13).weight(600).color(ON_WHITE))
}

/// How far something is, 0 to 1.
pub fn bar(done: f32, width: f32, tall: f32) -> Node {
    stack()
        .w(width)
        .h(tall)
        .rounded_full()
        .clip()
        .bg(rgba(0xffffff40))
        .child(
            stack()
                .w(width * done.clamp(0.0, 1.0))
                .h(tall)
                .rounded_full()
                .bg(INK),
        )
}
