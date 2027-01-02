//! One look for every surface: its colours, its few text sizes, how things move, and the controls.

use coffee::*;

use crate::{Icon, icon};

pub const INK: Color = Color::WHITE;
pub const DIM: Color = rgba(0xffffff80);
pub const FAINT: Color = rgba(0xffffff4d);
/// What holds a choice, and what lights under the pointer and the press.
pub const FACE: Color = rgba(0xffffff1a);
pub const LIT: Color = rgba(0xffffff33);
pub const PRESSED: Color = rgba(0xffffff47);
/// The chosen row of a list.
pub const SELECTED: Color = rgba(0xffffff1f);
pub const BLUE: Color = rgb(0x0a84ff);
pub const GREEN: Color = rgb(0x34c759);
pub const ORANGE: Color = rgb(0xff9f0a);
pub const RED: Color = rgb(0xff453a);

/// The only text sizes there are.
pub const SMALL: f32 = 10.0;
pub const BODY: f32 = 12.0;
pub const TITLE: f32 = 15.0;
pub const LARGE: f32 = 28.0;

/// How a control moves: model::spring's ISLAND, as Coffee counts springs.
pub const MOVE: Spring = Spring {
    duration: 0.307,
    damping: 0.683,
};

pub fn words(value: impl std::fmt::Display) -> Node {
    text(value).size(BODY).weight(600).color(INK)
}

/// A round button with an icon in it.
pub fn round(glyph: Icon, side: f32, glyph_side: f32, color: Color) -> Node {
    button(icon(glyph, glyph_side, color))
        .w(side)
        .h(side)
        .shrink(0.0)
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(rgba(0xffffff21))
        .hover(|n| n.bg(LIT))
        .active(|n| n.bg(PRESSED))
}

/// An on/off switch. `key` keeps its knob's motion.
pub fn toggle(key: impl std::fmt::Display, on: bool) -> Node {
    const SIZE: (f32, f32) = (30.0, 18.0);
    let knob = SIZE.1 - 4.0;
    stack()
        .key(format!("{key}-track"))
        .ax(Role::Checkbox)
        .ax_value(u8::from(on))
        .w(SIZE.0)
        .h(SIZE.1)
        .shrink(0.0)
        .rounded_full()
        .bg(if on { GREEN } else { LIT })
        .transition(Spring::SNAPPY)
        .child(
            stack()
                .key(format!("{key}-knob"))
                .absolute()
                .top(2)
                .left(if on { SIZE.0 - knob - 2.0 } else { 2.0 })
                .w(knob)
                .h(knob)
                .rounded_full()
                .bg(INK)
                .shadow(Shadow::SMALL)
                .transition(MOVE),
        )
}

/// A dot for each page of a strip; `turn` is given the page a click asks for.
pub fn dots<V: 'static>(
    key: &str,
    count: usize,
    at: usize,
    turn: impl Fn(&mut V, usize, &mut Cx) + Clone + 'static,
) -> Node {
    row().children((0..count).map(|page| {
        let turn = turn.clone();
        row()
            .w(12)
            .h(14)
            .items_center()
            .justify_center()
            .cursor(Cursor::Pointer)
            .label(format!("Page {}", page + 1))
            .child(
                row()
                    .key(format!("{key}-{page}"))
                    .w(6)
                    .h(6)
                    .rounded_full()
                    .bg(if page == at { INK } else { FAINT })
                    .transition(Spring::SNAPPY),
            )
            .on_click(move |this: &mut V, _, cx| turn(this, page, cx))
    }))
}

/// A file type's colour: one lightness for all, so no type shouts.
pub fn hue(hue: f32) -> Color {
    let (s, l) = (0.55, 0.45);
    let channel = |offset: f32| {
        let k = (offset + hue * 12.0) % 12.0;
        l - s * f32::min(l, 1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    Color {
        r: channel(0.0),
        g: channel(8.0),
        b: channel(4.0),
        a: 1.0,
    }
}
