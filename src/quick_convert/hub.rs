//! The ring's middle, after Tangerine's: the files' picture (a card behind it for several) over a
//! pill saying how big they are, or what the lit petal will do; on the formats, the way back.
//! Also each petal's words.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{AnyElement, FontWeight, ObjectFit, RenderImage, div, img, prelude::*, px, rgba};
use windows::Win32::System::Com::COINIT_MULTITHREADED;

use super::petal::{HUB, white};
use crate::icon;
use crate::icons::{Icon, icon as glyph_of};
use crate::transform::Options;
use model::ring_menu::{Choice, Pick};
use model::transform::{Kind, size};

/// The picture's side, logical pixels.
const PICTURE: f32 = 48.0;

/// The first file's picture and every file's size together, once read.
#[derive(Default)]
pub(super) struct Preview {
    pub picture: Option<Arc<RenderImage>>,
    pub bytes: Option<u64>,
}

/// Read the preview on a thread of its own: the shell's thumbnail can take a while.
pub(super) fn load(files: Vec<PathBuf>, side: i32) -> async_channel::Receiver<Preview> {
    let (tx, rx) = async_channel::bounded(1);
    let work = move || {
        let picture = (files.first()).and_then(|first| {
            crate::win32::with_com(COINIT_MULTITHREADED, || icon::load(first, side))
        });
        let bytes = (files.iter())
            .filter_map(|file| file.metadata().ok())
            .map(|meta| meta.len())
            .sum();
        tx.send_blocking(Preview {
            picture,
            bytes: Some(bytes),
        })
        .ok();
    };
    if let Err(err) = std::thread::Builder::new()
        .name("quick convert preview".into())
        .spawn(work)
    {
        crate::log(&format!("quick convert: no preview ({err})"));
    }
    rx
}

/// A petal's words: its name, and a second line where the panel's label has one in brackets.
pub(super) fn words(choice: Choice) -> (String, Option<String>) {
    match choice {
        Choice::Convert(_) => ("Convert".into(), None),
        Choice::Pick(Pick::Zip) => ("Zip".into(), None),
        Choice::Pick(Pick::Extract) => ("Extract".into(), None),
        Choice::Pick(Pick::More) => ("More".into(), None),
        Choice::Pick(Pick::Convert { kind, format }) => {
            let label = Options::conversions(kind)
                .get(format)
                .copied()
                .unwrap_or_default();
            match label.split_once(" (") {
                Some((name, rest)) => (name.into(), Some(rest.trim_end_matches(')').into())),
                None => match label.split_once(' ') {
                    Some((name, _)) if kind == Kind::Pdf => (name.into(), Some("pages".into())),
                    Some(_) | None => (label.into(), None),
                },
            }
        }
    }
}

pub(super) fn glyph(choice: Choice) -> Option<Icon> {
    match choice {
        Choice::Convert(_) => Some(Icon::Convert),
        Choice::Pick(Pick::Zip) => Some(Icon::Zip),
        Choice::Pick(Pick::Extract) => Some(Icon::FolderExport),
        Choice::Pick(Pick::More) => Some(Icon::Settings),
        Choice::Pick(Pick::Convert { .. }) => None,
    }
}

/// What picking `choice` does to `count` files, in a few words.
fn phrase(choice: Choice, count: usize) -> String {
    match choice {
        Choice::Convert(_) => "Convert to…".into(),
        Choice::Pick(Pick::Zip) if count == 1 => "Zip it".into(),
        Choice::Pick(Pick::Zip) => format!("Zip {count} files"),
        Choice::Pick(Pick::Extract) => "Extract here".into(),
        Choice::Pick(Pick::More) => "More options".into(),
        Choice::Pick(Pick::Convert { .. }) => format!("Convert to {}", words(choice).0),
    }
}

/// What the hub shows this frame.
pub(super) struct Hub<'a> {
    pub count: usize,
    pub preview: &'a Preview,
    /// The petal under the pointer or the arrows.
    pub lit: Option<Choice>,
    /// On the formats, where the middle goes back; and whether the pointer is over it.
    pub formats: bool,
    pub hovered: bool,
    /// The disc's scale, and how far its contents are in.
    pub scale: f32,
    pub shown: f32,
}

impl Hub<'_> {
    pub fn render(self, centre: (f32, f32)) -> AnyElement {
        let side = HUB * 2.0 * self.scale;
        let back = self.formats && self.lit.is_none();
        let words = match self.lit {
            Some(choice) => phrase(choice, self.count),
            None if self.formats => "Back".into(),
            None => match (self.count, self.preview.bytes) {
                (1, Some(bytes)) => size(bytes),
                (count, Some(bytes)) => format!("{count} files · {}", size(bytes)),
                (1, None) => String::new(),
                (count, None) => format!("{count} files"),
            },
        };
        let lit_back = back && self.hovered;
        let has_words = !words.is_empty();
        let (fill, colour) = if lit_back {
            (white(0.92), rgba(0x111111ff))
        } else {
            (rgba(0x000000a8), rgba(0xffffffee))
        };
        let pill = div()
            .mt(px(-10.0))
            .h(px(20.0))
            .max_w(px(side - 8.0))
            .px(px(9.0))
            .flex()
            .items_center()
            .gap(px(3.0))
            .rounded_full()
            .bg(fill)
            .border_1()
            .border_color(white(0.14))
            .text_size(px(10.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colour)
            .when(back, |pill| {
                pill.child(glyph_of(Icon::ChevronLeft, 11.0, colour))
            })
            .child(div().whitespace_nowrap().truncate().child(words));
        div()
            .absolute()
            .left(px(centre.0 - side / 2.0))
            .top(px(centre.1 - side / 2.0))
            .size(px(side))
            .rounded_full()
            .bg(white(if lit_back { 0.1 } else { 0.05 }))
            .border_1()
            .border_color(white(0.08))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .opacity(self.shown)
            .child(self.picture())
            .when(has_words, |hub| hub.child(pill))
            .into_any_element()
    }

    fn picture(&self) -> AnyElement {
        let front = match &self.preview.picture {
            Some(picture) => img(picture.clone())
                .size(px(PICTURE))
                .rounded(px(9.0))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .size(px(PICTURE))
                .rounded(px(10.0))
                .bg(white(0.1))
                .border_1()
                .border_color(white(0.12))
                .flex()
                .items_center()
                .justify_center()
                .child(glyph_of(Icon::File, 22.0, white(0.8)))
                .into_any_element(),
        };
        div()
            .relative()
            .size(px(PICTURE))
            .when(self.count > 1, |stack| {
                stack.child(
                    div()
                        .absolute()
                        .left(px(6.0))
                        .top(px(-6.0))
                        .size(px(PICTURE))
                        .rounded(px(10.0))
                        .bg(white(0.16))
                        .border_1()
                        .border_color(white(0.2)),
                )
            })
            .child(div().absolute().size_full().child(front))
            .into_any_element()
    }
}
