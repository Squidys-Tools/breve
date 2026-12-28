//! Drawing the page of files: the search, the files found down the left, and the selected one on
//! the right, its picture, its text or what is in it over what there is to say about it.

use std::ops::Range;
use std::path::Path;

use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, MouseMoveEvent, MouseUpEvent, ObjectFit,
    SharedString, StyledText, Window, div, img, prelude::*, px, rgb, rgba, uniform_list,
};
use jiff::tz::TimeZone;

use super::look::{Body, Shown};
use super::{FileRow, Palette, file_search};
use crate::clipboard::detail::{CODE_INK, MONO, code};
use crate::clipboard::view::{DIM, TEXT};
use crate::file_search::Status;
use crate::icons::{Icon, icon};
use crate::launcher::hour_24;
use crate::launcher::snippets::view::{action, back, divider, footer, pill};
use crate::launcher::view::{ICON, LIST, MUTED, ROW, SELECT, SOFT, WIDTH, search_bar};
use crate::sheen;
use model::cleaner::grouped;
use model::launcher::files::{date, is_code, kind};
use model::transform::size;

const NAMES: f32 = 300.0;
/// The most a name takes of a row in the list of apps, the rest being its folder's.
const NAME: f32 = 400.0;
const PAD: f32 = 16.0;
const FACTS: f32 = 58.0;
/// The preview's room for the file itself.
const BODY: f32 = LIST - FACTS;
const INNER: f32 = WIDTH - NAMES - 2.0 * PAD;
const LARGE_ICON: f32 = 96.0;
/// The whole rows the list shows.
pub(super) const ROWS: usize = (LIST / ROW) as usize;

impl Palette {
    /// The icon of a file, a glyph until it is read or where the desktop has none.
    pub(in crate::launcher) fn file_icon(&self, row: &FileRow) -> AnyElement {
        let picture =
            (row.entry.path.as_deref()).and_then(|path| self.looks.icon(path, row.is_folder));
        match picture {
            Some(picture) => img(picture)
                .size(px(ICON))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => icon(glyph(row.is_folder), 18.0, rgba(DIM)).into_any_element(),
        }
    }

    /// A file's row in the list of apps: its name, and the folder it is in.
    pub(in crate::launcher) fn file_row(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(file) = self.file_at(at) else {
            return div().into_any_element();
        };
        let selected = at == self.selected;
        div()
            .id(("row", at))
            .size_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(10.0))
            .rounded(px(sheen::ROW_RADIUS))
            .when(!selected, |row| row.hover(|row| row.bg(rgba(SOFT))))
            .child(
                (div().size(px(ICON)).flex_none().flex())
                    .items_center()
                    .justify_center()
                    .child(self.file_icon(file)),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(NAME))
                    .truncate()
                    .text_size(px(15.0))
                    .child(SharedString::from(file.entry.name.clone())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.0))
                    .text_color(rgba(MUTED))
                    .child(SharedString::from(file.place.clone())),
            )
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                this.hover_row(at, cx);
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.click(at, window, cx)))
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseUpEvent, _, cx| this.open_panel(at, cx)),
            )
            .into_any_element()
    }

    pub(in crate::launcher) fn files_page(&mut self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let Some(finder) = self.finder() else {
            return [div().into_any_element(), div().into_any_element()];
        };
        let leave = back(cx.listener(|this, _, _, cx| this.leave_files(cx)));
        let search = search_bar(
            &finder.query,
            "Search files\u{2026}",
            Some(leave.into_any_element()),
        );
        let any = !finder.rows.is_empty();
        let status = file_search::status();
        let content = match finder.chosen() {
            Some(chosen) => {
                let shown = div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(PAD))
                    .child(self.preview(chosen));
                div()
                    .h(px(LIST))
                    .flex()
                    .child(self.names(cx))
                    .child(div().w(px(1.0)).h_full().bg(rgba(SOFT)))
                    .child(shown)
            }
            None => empty(status, finder.query.trim().is_empty()),
        };
        let actions = pill()
            .child(
                action("file-open", "Open", &["\u{21b5}"], any)
                    .font_weight(FontWeight::SEMIBOLD)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(at) = this.finder().map(|finder| finder.selected) {
                            this.open_file(at, cx);
                        }
                    })),
            )
            .child(divider())
            .child(
                action("file-place", "Open File Location", &["Ctrl", "O"], any).on_click(
                    cx.listener(|this, _, _, cx| {
                        if let Some(at) = this.finder().map(|finder| finder.selected) {
                            this.open_location(at, cx);
                        }
                    }),
                ),
            )
            .child(divider())
            .child(
                action("file-actions", "Actions", &["Ctrl", "K"], any).on_click(cx.listener(
                    |this, _, _, cx| match (&this.panel, this.finder()) {
                        (None, Some(finder)) => this.open_panel(finder.selected, cx),
                        (Some(_), _) | (None, None) => this.close_panel(cx),
                    },
                )),
            );
        let said = match status {
            Status::Ready(count) => format!("{} files and folders", grouped(count as u64)),
            Status::Reading => "Reading your files\u{2026}".to_owned(),
            Status::Off | Status::TooMany => String::new(),
        };
        let body = div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(content)
            .child(footer(Some(said), actions))
            .into_any_element();
        [search.into_any_element(), body]
    }

    fn names(&self, cx: &mut Context<Self>) -> Div {
        let Some(finder) = self.finder() else {
            return div();
        };
        let rows = cx.processor(|this, range: Range<usize>, _: &mut Window, cx| {
            this.look_at(range.clone(), cx);
            range.map(|at| this.name_row(at, cx)).collect::<Vec<_>>()
        });
        let list = uniform_list("file-names", finder.rows.len(), rows)
            .size_full()
            .track_scroll(&finder.scroll);
        div()
            .w(px(NAMES))
            .h_full()
            .flex_none()
            .px(px(8.0))
            .pt(px(4.0))
            .child(list)
    }

    /// Ask for the icons of the rows on screen, beside the preview.
    fn look_at(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let (size, side) = (self.icon_size(), (INNER * self.scale) as i32);
        let Some(finder) = self.finder() else {
            return;
        };
        let rows = finder.rows.get(range).unwrap_or(&[]);
        let files: Vec<_> = rows.iter().filter_map(FileRow::look).collect();
        let preview = finder.chosen().and_then(FileRow::look);
        let preview = preview.map(|(path, is_folder)| (path, is_folder, side));
        (self.looks).want(files, size, preview, cx, |palette: &mut Self| {
            &mut palette.looks
        });
    }

    fn name_row(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some((finder, row)) =
            (self.finder()).and_then(|finder| Some((finder, finder.rows.get(at)?)))
        else {
            return div().into_any_element();
        };
        let selected = at == finder.selected;
        let words = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .truncate()
                    .text_size(px(14.0))
                    .line_height(px(18.0))
                    .child(SharedString::from(row.entry.name.clone())),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(11.0))
                    .line_height(px(15.0))
                    .text_color(rgba(MUTED))
                    .child(SharedString::from(row.place.clone())),
            );
        div()
            .id(("file", at))
            .w_full()
            .h(px(ROW))
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(10.0))
            .rounded(px(sheen::ROW_RADIUS))
            .when(selected, |row| row.bg(rgba(SELECT)))
            .child(
                div()
                    .size(px(ICON))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.file_icon(row)),
            )
            .child(words)
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                if this.panel.is_none()
                    && let Some(finder) = this.finder_mut()
                    && finder.selected != at
                {
                    finder.selected = at;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.open_file(at, cx)))
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseUpEvent, _, cx| this.open_panel(at, cx)),
            )
            .into_any_element()
    }

    fn preview(&self, chosen: &FileRow) -> Div {
        let path = chosen.entry.path.as_deref().unwrap_or(Path::new(""));
        let shown = self.looks.shown(path);
        let body = div()
            .h(px(BODY))
            .w_full()
            .py(px(12.0))
            .overflow_hidden()
            .children(shown.map(|shown| body(shown, chosen)));
        let mut facts = vec![kind(path, chosen.is_folder)];
        if let Some(shown) = shown {
            facts.extend(shown.size.map(size));
            let modified = shown.modified;
            facts.extend(modified.map(|at| date(at, TimeZone::system(), hour_24())));
        }
        let facts = div()
            .h(px(FACTS))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.0))
            .border_t_1()
            .border_color(rgba(SOFT))
            .child(
                div()
                    .truncate()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(SharedString::from(chosen.entry.name.clone())),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(rgba(DIM))
                    .child(facts.join("  \u{b7}  ")),
            );
        div().size_full().child(body).child(facts)
    }
}

fn glyph(is_folder: bool) -> Icon {
    match is_folder {
        true => Icon::Folder,
        false => Icon::File,
    }
}

fn centred() -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
}

fn body(shown: &Shown, chosen: &FileRow) -> Div {
    match &shown.body {
        Body::Picture(picture) => centred().child(
            img(picture.clone())
                .size_full()
                .object_fit(ObjectFit::ScaleDown),
        ),
        Body::Text(text) if is_code(&shown.path) => div()
            .whitespace_nowrap()
            .font_family(MONO)
            .text_size(px(12.0))
            .line_height(px(17.0))
            .text_color(rgb(CODE_INK))
            .child(code(text.clone())),
        Body::Text(text) => div()
            .text_size(px(13.0))
            .line_height(px(19.0))
            .text_color(rgba(TEXT))
            .child(StyledText::new(SharedString::from(text.clone()))),
        Body::Folder(inside, _) if inside.is_empty() => centred()
            .text_color(rgba(MUTED))
            .child("This folder is empty"),
        Body::Folder(inside, more) => contents(inside, *more),
        Body::Icon(Some(picture)) => centred().child(
            img(picture.clone())
                .size(px(LARGE_ICON))
                .object_fit(ObjectFit::Contain),
        ),
        Body::Icon(None) => centred().child(icon(glyph(chosen.is_folder), 64.0, rgba(MUTED))),
        Body::Gone => centred()
            .text_color(rgba(MUTED))
            .child("It isn't there any more"),
    }
}

fn contents(inside: &[(String, bool)], more: usize) -> Div {
    let line = |glyph: Option<Icon>, name: SharedString| {
        div()
            .h(px(25.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(px(13.0))
            .child(
                (div().size(px(16.0)).flex_none())
                    .children(glyph.map(|glyph| icon(glyph, 15.0, rgba(DIM)))),
            )
            .child(div().flex_1().min_w_0().truncate().child(name))
    };
    let rows = (inside.iter())
        .map(|(name, is_folder)| line(Some(glyph(*is_folder)), SharedString::from(name.clone())));
    let rest = (more > 0).then(|| {
        line(
            None,
            SharedString::from(format!("and {} more", grouped(more as u64))),
        )
        .text_color(rgba(MUTED))
    });
    div().children(rows).children(rest)
}

/// What the page says when it lists nothing.
fn empty(status: Status, is_blank: bool) -> Div {
    let (says, more) = match status {
        Status::Reading => (
            "Reading your files for the first time",
            "This takes a moment, once",
        ),
        Status::Off => (
            "No folders to search",
            "Choose them in Breve's settings, under Files",
        ),
        Status::TooMany => (
            "Too many files to search",
            "Choose fewer folders in Breve's settings, under Files",
        ),
        Status::Ready(_) if is_blank => (
            "Search your files",
            "Try part of a name, a folder, or ext:pdf",
        ),
        Status::Ready(_) => (
            "No files found",
            "Settings, under Files, can add more folders",
        ),
    };
    centred()
        .h(px(LIST))
        .text_size(px(14.0))
        .text_color(rgba(MUTED))
        .child(div().text_color(rgba(TEXT)).child(says))
        .child(more)
}
