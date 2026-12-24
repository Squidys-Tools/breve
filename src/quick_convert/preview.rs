//! What the menu acts on, at its left: the files' picture (a card behind it for several), their name
//! and size. Also each choice's words.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AnyElement, Div, FontWeight, ObjectFit, RenderImage, Rgba, div, img, prelude::*, px, rgba,
};

use crate::icon;
use crate::icons::{Icon, icon as glyph_of};
use crate::transform::Options;
use model::convert_menu::{BAR, Choice, FILES, Pick};
use model::transform::{Kind, size};

/// The picture's side and corners, logical pixels.
const PICTURE: f32 = 40.0;
const CORNER: f32 = 10.0;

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
        let picture = (files.first())
            .and_then(|first| crate::os::with_mta(|| icon::load_cover(first, side, 1.0, None)));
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

/// A choice's words: its name, and a second line where the panel's label has one in brackets.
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

fn white(alpha: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

/// The files at the bar's left. `formats` while it asks for one.
pub(super) fn files(files: &[PathBuf], preview: &Preview, formats: bool) -> Div {
    let name = match files {
        [file] => (file.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        [] | [_, ..] => format!("{} files", files.len()),
    };
    let line = if formats {
        Some("Convert to".to_string())
    } else {
        preview.bytes.map(size)
    };
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(1.0))
        .child(
            div()
                .truncate()
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(white(1.0))
                .child(name),
        )
        .children(line.map(|line| div().text_size(px(11.0)).text_color(white(0.7)).child(line)));
    div()
        .absolute()
        .left_0()
        .top_0()
        .h(px(BAR))
        .w(px(FILES))
        .pl(px((BAR - PICTURE) / 2.0))
        .pr(px(10.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(picture(files.len(), preview))
        .child(words)
}

/// The first file's picture filling an even square, whatever its shape.
fn picture(count: usize, preview: &Preview) -> AnyElement {
    let tile = || {
        div()
            .size(px(PICTURE))
            .flex_none()
            .rounded(px(CORNER))
            .bg(white(0.14))
    };
    let front = match &preview.picture {
        Some(picture) => tile().child(
            img(picture.clone())
                .size(px(PICTURE))
                .rounded(px(CORNER))
                .object_fit(ObjectFit::Fill),
        ),
        None => (tile().flex().items_center().justify_center()).child(glyph_of(
            Icon::File,
            20.0,
            white(0.85),
        )),
    };
    div()
        .relative()
        .size(px(PICTURE))
        .flex_none()
        .when(count > 1, |stack| {
            let behind = tile().absolute().left(px(4.0)).top(px(-4.0));
            stack.child(behind.bg(rgba(0xffffff40)))
        })
        .child(front)
        .into_any_element()
}
