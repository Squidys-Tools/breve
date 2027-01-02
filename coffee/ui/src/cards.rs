//! The cards of a run: each shows its file, how far it is, and then what came of it.

use std::path::PathBuf;

use breve_core::transform::{Act as On, Card, Cards, STAGE, Status};
use coffee::*;
use model::rise::SIDE;
use model::transform_card::Headline;

use crate::controls::bar;
use crate::pictures::Pictures;
use crate::style::*;
use crate::transform::{TransformView, does};
use crate::{Icon, icon};

const CARD: (f32, f32) = (208.0, 156.0);
const GAP: f32 = 10.0;
const ROUND: f32 = 20.0;
const WIDE: f32 = CARD.0 - 28.0;

/// Where the cards are on their stage, stacked up from its bottom at the right.
pub fn places(cards: &Cards) -> Vec<Rect> {
    let count = cards.showing().count() as f32;
    let tall = count * CARD.1 + (count - 1.0) * GAP;
    let left = STAGE.0 - SIDE - CARD.0;
    if tall > STAGE.1 {
        // They scroll, and what scrolls takes the wheel between them too.
        return vec![Rect {
            x: left,
            y: 0.0,
            w: CARD.0,
            h: STAGE.1,
        }];
    }
    (0..count as usize)
        .map(|at| Rect {
            x: left,
            y: STAGE.1 - tall + at as f32 * (CARD.1 + GAP),
            w: CARD.0,
            h: CARD.1,
        })
        .collect()
}

pub fn cards(cards: &Cards, pictures: &Pictures<PathBuf>) -> Node {
    let drawn = cards
        .showing()
        .map(|(at, card)| self::card(cards, at, card, pictures));
    col()
        .key("cards")
        .absolute()
        .right(SIDE)
        .bottom(0)
        .w(CARD.0)
        .max_h(STAGE.1)
        .gap(GAP)
        .scroll_y()
        .opacity(cards.shown)
        .children(drawn)
        .on_hover(|this: &mut TransformView, e, cx| this.act(On::Hover(e.value > 0.0), cx))
}

fn card(cards: &Cards, at: usize, card: &Card, pictures: &Pictures<PathBuf>) -> Node {
    let done = matches!(card.status, Status::Done(..));
    // Blurred while it waits or works.
    let pixels = match done {
        true => pictures.of(&card.source),
        false => pictures.soft(&card.source),
    };
    let picture = pixels.map(|pixels| {
        image(pixels)
            .absolute()
            .inset(0)
            .w(CARD.0)
            .h(CARD.1)
            .rounded(ROUND)
            .opacity(if done { 1.0 } else { 0.8 })
    });
    let shade = Gradient::linear(
        180.0,
        &[(0.35, Color::BLACK.alpha(0.0)), (1.0, rgba(0x000000b8))],
    );
    let circle = |glyph: Node, name: &str, act: On| {
        button(glyph)
            .w(28)
            .h(28)
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(rgba(0x00000080))
            .border(1, rgba(0xffffff2e))
            .hover(|n| n.bg(rgba(0xffffff66)))
            .label(name)
            .on_click(does(act))
    };
    let first = match done {
        true => circle(icon(Icon::Close, 14.0, INK), "Put away", On::Dismiss(at)),
        false => circle(stack().w(10).h(10).rounded(2).bg(INK), "Stop", On::Stop),
    };
    let copy = done.then(|| {
        let glyph = if card.copied { Icon::Tick } else { Icon::Copy };
        circle(icon(glyph, 15.0, INK), "Copy", On::Copy(at))
    });
    let last = row().gap(6).child(copy).child(circle(
        icon(Icon::Open, 16.0, INK),
        "Open",
        On::OpenFile(at),
    ));
    stack()
        .w(CARD.0)
        .h(CARD.1)
        .shrink(0.0)
        .rounded(ROUND)
        .clip()
        .opaque()
        .bg(rgb(0x1c1c1e))
        .child(picture)
        .child(
            stack()
                .absolute()
                .inset(0)
                .rounded(ROUND)
                .bg_gradient(shade),
        )
        .child(first.absolute().top(10).left(10))
        .child(last.absolute().top(10).right(10))
        .child(
            caption(cards, &card.status)
                .absolute()
                .left(14)
                .bottom(12)
                .w(WIDE),
        )
        .child(
            stack()
                .absolute()
                .inset(0)
                .rounded(ROUND)
                .passthrough()
                .border(1, rgba(0xffffff2e)),
        )
}

fn caption(cards: &Cards, status: &Status) -> Node {
    let working = |label: &str, done: f32| {
        col()
            .gap(8)
            .child(text(label).size(TITLE).weight(600).color(INK).truncate())
            .child(bar(done, WIDE, 4.0))
    };
    match status {
        Status::Waiting => working("Waiting", 0.0),
        Status::Working(done, Some(label)) => working(label, *done),
        Status::Working(done, None) => working(&format!("{}…", cards.action.label()), *done),
        Status::Done(made, _) => {
            let headline = made.headline();
            let size = headline.font_size(WIDE, 7.0, 18.0);
            let big = |value: &str, color| {
                text(value)
                    .size(size)
                    .weight(700)
                    .font(Font::TABULAR)
                    .color(color)
            };
            let first = match &headline {
                Headline::Sizes(before, after) => row()
                    .gap(7)
                    .child(big(before, rgb(0xff6961)))
                    .child(big("→", rgba(0xffffffd9)))
                    .child(big(after, rgb(0xa9a8ff))),
                Headline::Text(words) => row().child(big(words, INK)),
            };
            col().gap(2).child(first).child(
                text(made.detail())
                    .size(BODY)
                    .weight(600)
                    .color(INK)
                    .truncate(),
            )
        }
    }
}
