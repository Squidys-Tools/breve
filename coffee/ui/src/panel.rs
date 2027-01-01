//! What can be done with a row, in a card over the bottom right of a palette.

use coffee::*;

use crate::keys::keys;
use crate::style::*;

const WIDTH: f32 = 300.0;
const ROW: f32 = 34.0;
const ROWS: f32 = 7.0;
const PAD: f32 = 6.0;
const ROUND: f32 = 12.0;

/// One thing to do: what it is called, and the keys that do it without the card.
pub struct Line<'a> {
    pub label: &'a str,
    pub keys: &'a [&'a str],
}

/// The card, titled `title`, with its own search at its foot. `point` and `run` are told a line.
pub fn panel<V: 'static>(
    title: &str,
    lines: &[Line],
    lit: usize,
    search: Node,
    point: impl Fn(&mut V, usize, &mut Cx) + Clone + 'static,
    run: impl Fn(&mut V, &mut Cx) + Clone + 'static,
) -> Node {
    let rows = lines.iter().enumerate().map(|(at, line)| {
        let (point, run) = (point.clone(), run.clone());
        row()
            .h(ROW)
            .shrink(0.0)
            .pl(12)
            .pr(7)
            .gap(8)
            .items_center()
            .rounded(ROUND)
            .bg(if at == lit {
                SELECTED
            } else {
                Color::TRANSPARENT
            })
            .child(text(line.label).size(13).truncate().grow())
            .child(keys(line.keys))
            .on_hover(move |this: &mut V, e, cx| {
                if e.value > 0.0 {
                    point(this, at, cx);
                }
            })
            .on_click(move |this: &mut V, _, cx| run(this, cx))
    });
    let none = lines.is_empty().then(|| {
        row()
            .h(ROW)
            .px(12)
            .items_center()
            .child(text("No matching actions").size(13).color(DIM))
    });
    card(title)
        .child(
            col()
                .key("actions")
                .max_h(ROW * ROWS)
                .scroll_y()
                .children(rows)
                .child(none),
        )
        .child(foot(search))
}

/// The card's foot, with its field in it.
pub fn foot(field: Node) -> Node {
    row()
        .h(ROW)
        .mt(PAD)
        .px(12)
        .items_center()
        .rounded(ROUND)
        .bg(FACE)
        .child(field.grow())
}

/// The card on its own.
pub fn card(title: &str) -> Node {
    col()
        .key("panel")
        .absolute()
        .right(9)
        .bottom(crate::keys::FOOTER + 2.0)
        .w(WIDTH)
        .p(PAD)
        .rounded(ROUND + PAD)
        .opaque()
        .bg(rgba(0x161618f7))
        .border(1, rgba(0xffffff1f))
        .shadow(Shadow::FLOAT)
        .child(
            row()
                .h(26)
                .px(12)
                .items_center()
                .child(text(title).size(11).weight(600).color(DIM).truncate()),
        )
}

/// The card's field.
pub fn field(key: &str, value: &str, hint: &str) -> Node {
    input(value)
        .key(key)
        .placeholder(hint)
        .caret_color(INK)
        .size(13)
        .color(INK)
}
