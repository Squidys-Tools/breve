//! What the clipboard palette shows of the copy it is on: a large preview, and its facts under it.

use breve_core::clipboard::{LIST, Of, SIZE};
use coffee::*;
use model::clip_kind::{self, Kind};
use model::clip_list::details;
use model::clipboard::{Content, Entry};
use model::highlight::{Token, highlight};

use crate::clipboard::PAD;
use crate::pictures::Pictures;
use crate::style::*;
use crate::{Icon, icon};

const WIDE: f32 = SIZE.0 - LIST.0 - 3.0 * PAD;
const INSET: f32 = 16.0;
/// As much of a text as the card can show.
const SHOWN: usize = 1200;
const CODE: Color = rgb(0xd6deeb);

pub fn glyph(kind: Kind) -> Icon {
    match kind {
        Kind::Text | Kind::Color => Icon::Copy,
        Kind::Link => Icon::Open,
        Kind::Code => Icon::CopyText,
        Kind::Image => Icon::Display,
        Kind::Files => Icon::File,
    }
}

pub fn detail(entry: &Entry, pictures: &Pictures<Of>) -> Node {
    let kind = entry.content.kind();
    let facts = details(&entry.content, kind)
        .into_iter()
        .map(|(label, value)| {
            row()
                .px(10)
                .py(5)
                .gap(5)
                .rounded_full()
                .bg(rgba(0xffffff14))
                .child(text(label).size(12).color(DIM))
                .child(text(value).size(12).truncate())
        });
    col()
        .w(WIDE)
        .h_full()
        .gap(8)
        .pb(PAD)
        .child(
            col()
                .grow()
                .min_h(0)
                .p(INSET)
                .rounded(18)
                .clip()
                .bg(rgb(0x1c1c1e))
                .border(1, rgba(0xffffff0f))
                .child(preview(entry, kind, pictures)),
        )
        .child(row().gap(6).shrink(0.0).children(facts))
}

fn centred() -> Node {
    col().size_full().items_center().justify_center().gap(10)
}

fn preview(entry: &Entry, kind: Kind, pictures: &Pictures<Of>) -> Node {
    match &entry.content {
        Content::Text(value) => words_of(value, kind),
        Content::Image { .. } => match pictures.of(&Of::Image(entry.id)) {
            Some(pixels) => image(pixels).size_full().contain().rounded(8),
            None => centred().child(icon(Icon::Display, 40.0, DIM)),
        },
        Content::Files(files) => {
            let picture = files
                .first()
                .and_then(|file| pictures.of(&Of::Path(file.clone())));
            let names = files.iter().take(4).map(|file| {
                let name = file.file_name().unwrap_or(file.as_os_str());
                text(name.to_string_lossy()).size(14).truncate()
            });
            let more = (files.len() > 4).then(|| {
                text(format!("and {} more", files.len() - 4))
                    .size(12)
                    .color(DIM)
            });
            centred()
                .child(match picture {
                    Some(pixels) => image(pixels).w(96).h(64).contain().rounded(6),
                    None => icon(Icon::File, 56.0, DIM),
                })
                .children(names)
                .child(more)
        }
    }
}

fn words_of(value: &str, kind: Kind) -> Node {
    let start = &value[..value.floor_char_boundary(SHOWN)];
    match kind {
        Kind::Color => {
            let [r, g, b] = clip_kind::color(value.trim()).unwrap_or_default();
            let color = rgb(u32::from_be_bytes([0, r, g, b]));
            centred()
                .child(stack().w_full().grow().rounded(12).border(1, LIT).bg(color))
                .child(text(value.trim()).size(18).weight(600))
        }
        Kind::Link => centred()
            .child(icon(Icon::Open, 40.0, DIM))
            .child(text(clip_kind::host(value)).size(18).weight(600).truncate())
            .child(text(start).size(12).color(DIM).text_center().lines(3)),
        Kind::Code => code(start),
        Kind::Text | Kind::Image | Kind::Files => text(start).size(14).line_height(1.45),
    }
}

/// Code, coloured by `model::highlight`.
fn code(value: &str) -> Node {
    let plain = |from: usize, to: usize| span(&value[from..to]).color(CODE);
    let mut spans = Vec::new();
    let mut at = 0;
    for (range, token) in highlight(value) {
        let part = span(&value[range.clone()]);
        spans.push(plain(at, range.start));
        spans.push(match token {
            Token::Keyword => part.color(rgb(0xc792ea)),
            Token::Str => part.color(rgb(0xc3e88d)),
            Token::Comment => part.color(rgb(0x7f848e)).italic(),
            Token::Number => part.color(rgb(0xf78c6c)),
        });
        at = range.end;
    }
    spans.push(plain(at, value.len()));
    rich(spans.into_iter().map(|part| part.mono()))
        .size(12)
        .line_height(1.5)
}
