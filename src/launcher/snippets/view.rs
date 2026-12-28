//! Drawing the snippet search in the launcher's materials: the names and keywords down the left,
//! the selected one's text on the right, and the pieces its form and questions share.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, HighlightStyle, MouseMoveEvent,
    SharedString, Stateful, StyledText, Window, div, prelude::*, px, rgba,
};

use super::super::palette::Palette;
use super::super::view::{
    FOOTER, KEYCAP, LIST, MUTED, ROW, SEARCH, SELECT, SOFT, keycap, search_bar,
};
use super::Over;
use super::field::PLACEHOLDER;
use crate::clipboard::view::{DIM, TEXT};
use crate::icons::{Icon, icon};
use crate::os;
use crate::sheen;
use crate::snippets;
use model::snippets::Snippet;
use model::snippets::placeholder::spans;

const NAMES: f32 = 270.0;
/// The most of a text the preview lays out: it shows how it starts, not all of a book.
const SHOWN: usize = 4000;

/// What Enter does with a snippet.
pub(super) fn put_label(copy: bool) -> &'static str {
    match !copy && os::typing::reaches() {
        true => "Paste Snippet",
        false => "Copy Snippet",
    }
}

impl Palette {
    pub(in crate::launcher) fn snippets_page(&mut self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let Some(drawer) = self.drawer() else {
            return [div().into_any_element(), div().into_any_element()];
        };
        match drawer.over {
            Over::Nothing => {}
            Over::Edit(_) => return self.edit_page(cx),
            Over::Ask(_) => return self.ask_page(cx),
        }
        let back = back(cx.listener(|this, _, _, cx| this.leave_page(cx)));
        let search = search_bar(
            &drawer.query,
            "Search snippets\u{2026}",
            Some(back.into_any_element()),
        );
        let library = snippets::library();
        let found: Vec<&Snippet> = (library.matching(&drawer.query).into_iter())
            .map(|(_, snippet)| snippet)
            .collect();
        let selected = drawer.selected;
        let content = match found.get(selected) {
            Some(snippet) => {
                let rows = (found.iter().enumerate())
                    .map(|(at, snippet)| name_row(at, snippet, at == selected, cx));
                let names = div()
                    .id("snippet-names")
                    .w(px(NAMES))
                    .h_full()
                    .flex_none()
                    .px(px(8.0))
                    .pt(px(6.0))
                    .overflow_y_scroll()
                    .track_scroll(&drawer.scroll)
                    .children(rows.collect::<Vec<_>>());
                div()
                    .h(px(LIST))
                    .flex()
                    .child(names)
                    .child(div().w(px(1.0)).h_full().bg(rgba(SOFT)))
                    .child(preview(snippet))
                    .into_any_element()
            }
            None if library.is_empty() => none_yet(cx).into_any_element(),
            None => empty().child("No snippet found").into_any_element(),
        };
        let any = !found.is_empty();
        let doomed = drawer.doomed.is_some();
        let said = drawer.note.clone();
        drop(found);
        drop(library);
        let mut actions = pill().child(
            action("snippet-enter", put_label(false), &["\u{21b5}"], any)
                .font_weight(FontWeight::SEMIBOLD)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.choose_snippet(false, window, cx);
                })),
        );
        // What is said about the last action takes the room of the less used ones.
        let all = said.is_none();
        if all && os::typing::reaches() {
            actions = actions.child(divider()).child(
                action("snippet-copy", "Copy", &["Ctrl", "\u{21b5}"], any).on_click(
                    cx.listener(|this, _, window, cx| this.choose_snippet(true, window, cx)),
                ),
            );
        }
        let delete = if doomed { "Delete for good" } else { "Delete" };
        let mut actions = actions.child(divider()).child(
            action("snippet-edit", "Edit", &["Ctrl", "E"], any)
                .on_click(cx.listener(|this, _, _, cx| this.edit_snippet(cx))),
        );
        if all {
            actions = actions
                .child(divider())
                .child(
                    action("snippet-delete", delete, &["Ctrl", "\u{232b}"], any)
                        .on_click(cx.listener(|this, _, _, cx| this.delete_snippet(cx))),
                )
                .child(divider())
                .child(
                    action("snippet-new", "New", &["Ctrl", "N"], true)
                        .on_click(cx.listener(|this, _, _, cx| this.new_snippet(cx))),
                );
        }
        let body = div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(content)
            .child(footer(said, actions))
            .into_any_element();
        [search.into_any_element(), body]
    }
}

fn name_row(at: usize, snippet: &Snippet, selected: bool, cx: &mut Context<Palette>) -> AnyElement {
    div()
        .id(("snippet", at))
        .h(px(ROW - 6.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .rounded(px(sheen::ROW_RADIUS))
        .when(selected, |row| row.bg(rgba(SELECT)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(14.0))
                .child(SharedString::from(snippet.name.clone())),
        )
        .children(snippet.keyword.clone().map(cap))
        .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
            if let Some(drawer) = this.drawer_mut()
                && drawer.selected != at
            {
                drawer.selected = at;
                drawer.doomed = None;
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, _, window, cx| {
            if let Some(drawer) = this.drawer_mut() {
                drawer.selected = at;
            }
            this.choose_snippet(false, window, cx);
        }))
        .into_any_element()
}

/// A keyword, in a cap as keys are.
fn cap(keyword: String) -> Div {
    div()
        .flex_none()
        .max_w(px(110.0))
        .truncate()
        .px(px(6.0))
        .py(px(1.0))
        .rounded(px(5.0))
        .bg(rgba(KEYCAP))
        .text_size(px(12.0))
        .text_color(rgba(DIM))
        .child(SharedString::from(keyword))
}

fn preview(snippet: &Snippet) -> Stateful<Div> {
    let text = &snippet.text[..snippet.text.floor_char_boundary(SHOWN)];
    let coloured = (spans(text).into_iter())
        .map(|span| (span, HighlightStyle::color(rgba(PLACEHOLDER).into())));
    let text = StyledText::new(SharedString::from(text.to_owned())).with_highlights(coloured);
    div()
        .id("snippet-preview")
        .flex_1()
        .min_w_0()
        .h_full()
        .px(px(18.0))
        .py(px(14.0))
        .overflow_y_scroll()
        .text_size(px(14.0))
        .line_height(px(21.0))
        .text_color(rgba(TEXT))
        .child(text)
}

fn empty() -> Div {
    div()
        .h(px(LIST))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .text_size(px(14.0))
        .text_color(rgba(MUTED))
}

fn none_yet(cx: &mut Context<Palette>) -> Div {
    let button = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .px(px(14.0))
            .py(px(6.0))
            .rounded_full()
            .bg(rgba(SOFT))
            .hover(|button| button.bg(rgba(KEYCAP)))
            .text_size(px(13.0))
            .text_color(rgba(TEXT))
            .child(label)
    };
    let new = button("first-snippet", "Create Snippet")
        .on_click(cx.listener(|this, _, _, cx| this.new_snippet(cx)));
    let import = button("import-snippets", "Import from Raycast").on_click(cx.listener(
        |this, _, window, cx| {
            this.run_words("breve:import-snippets", window, cx);
        },
    ));
    empty()
        .child(div().text_color(rgba(TEXT)).child("No snippets yet"))
        .child("Save text you type often, and type its keyword to get it")
        .child(
            div()
                .mt(px(10.0))
                .flex()
                .gap(px(8.0))
                .child(new)
                .child(import),
        )
}

pub(in crate::launcher) fn back(
    leave: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id("snippets-back")
        .size(px(26.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .bg(rgba(SOFT))
        .hover(|back| back.bg(rgba(KEYCAP)))
        .child(icon(Icon::ChevronLeft, 16.0, rgba(DIM)))
        .on_click(leave)
}

/// The band across the top of the form and the questions, where the search has its field.
pub(super) fn heading(
    title: impl Into<SharedString>,
    leave: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .h(px(SEARCH))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(16.0))
        .border_b_1()
        .border_color(rgba(SOFT))
        .child(back(leave))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
}

pub(in crate::launcher) fn pill() -> Div {
    div()
        .h(px(32.0))
        .flex_none()
        .flex()
        .items_center()
        .rounded_full()
        .bg(rgba(SOFT))
        .text_size(px(13.0))
}

pub(in crate::launcher) fn divider() -> Div {
    div().w(px(1.0)).h(px(18.0)).bg(rgba(KEYCAP))
}

pub(in crate::launcher) fn action(
    id: &'static str,
    label: &'static str,
    keys: &[&'static str],
    usable: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .h_full()
        .flex()
        .items_center()
        .gap(px(6.0))
        .pl(px(12.0))
        .pr(px(7.0))
        .rounded_full()
        .when(!usable, |action| action.opacity(0.4))
        .hover(|action| action.bg(rgba(KEYCAP)))
        .child(label)
        .children(keys.iter().map(|key| keycap(*key)))
}

/// The band along the bottom: what there is to say, and what can be done.
pub(in crate::launcher) fn footer(said: Option<String>, actions: Div) -> Div {
    div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .h(px(FOOTER))
        .flex()
        .items_center()
        .gap(px(12.0))
        .pl(px(20.0))
        .pr(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(13.0))
                .text_color(rgba(DIM))
                .children(said.map(SharedString::from)),
        )
        .child(actions)
}
