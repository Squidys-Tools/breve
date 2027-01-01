//! The band under a palette that says what its keys do, and the keys themselves. Each thing sits as
//! far inside what holds it as its corner is smaller, so the corners run parallel.

use coffee::*;

use crate::style::*;
use crate::{Icon, icon};

pub const FOOTER: f32 = 48.0;
const EDGE: f32 = 9.0;
const ACTION: f32 = 30.0;
const KEY: f32 = 20.0;
const KEY_INK: Color = rgba(0xffffffb8);
const QUIET: Color = rgba(0xffffffa6);

fn key(name: &str) -> Node {
    let cap = row()
        .h(KEY)
        .min_w(KEY)
        .shrink(0.0)
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(FACE);
    let glyph = match name {
        "Enter" => Some(Icon::Enter),
        "Backspace" => Some(Icon::Backspace),
        "Down" => Some(Icon::ChevronDown),
        _ => None,
    };
    match glyph {
        Some(glyph) => cap.child(icon(glyph, 12.0, KEY_INK)),
        None if name.len() == 1 => cap.child(text(name).size(11).color(KEY_INK)),
        None => cap.px(7).child(text(name).size(11).color(KEY_INK)),
    }
}

/// Keys pressed together.
pub fn keys(names: &[&str]) -> Node {
    row()
        .gap(3)
        .shrink(0.0)
        .children(names.iter().map(|name| key(name)))
}

/// Something typed to reach a thing: outlined, where a key is filled.
pub fn tag(value: &str) -> Node {
    row()
        .h(KEY)
        .px(8)
        .shrink(0.0)
        .items_center()
        .rounded_full()
        .border(1, rgba(0xffffff29))
        .child(text(value).size(11).color(QUIET))
}

/// What a key does. The `main` one is a button at rest, the others words until pointed at.
pub fn action(label: &str, names: &[&str], main: bool, held: bool) -> Node {
    let words = text(label)
        .size(13)
        .weight(if main { 600 } else { 400 })
        .color(if main || held { INK } else { QUIET });
    button(row().gap(8).items_center().child(words).child(keys(names)))
        .h(ACTION)
        .shrink(0.0)
        .items_center()
        .pl(12)
        .pr((ACTION - KEY) / 2.0)
        .rounded_full()
        .bg(match (held, main) {
            (true, _) => LIT,
            (false, true) => rgba(0xffffff21),
            (false, false) => Color::TRANSPARENT,
        })
        .hover(move |n| n.bg(if main { LIT } else { FACE }))
        .active(|n| n.bg(PRESSED))
}

pub fn footer(left: Node, actions: impl IntoIterator<Item = Node>) -> Node {
    row()
        .w_full()
        .h(FOOTER)
        .shrink(0.0)
        .px(EDGE)
        .gap(4)
        .items_center()
        .child(left)
        .child(spacer())
        .children(actions)
}
