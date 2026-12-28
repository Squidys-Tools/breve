//! The calculator's history, a page of the launcher: the calculations whose answer was copied or
//! reused, newest first, searched by question or answer. Enter copies an answer, Ctrl+Enter takes
//! its question back to the search, Ctrl+Backspace forgets it, Esc goes back to the list.

use gpui::{
    AnyElement, ClipboardItem, ClipboardKind, Context, Div, FontWeight, KeyDownEvent,
    MouseMoveEvent, ScrollHandle, SharedString, Window, div, prelude::*, px, rgba,
};

use super::palette::{Page, Palette, now};
use super::store;
use super::view::{FOOTER, KEYCAP, LIST, MUTED, ROW, SELECT, SOFT, keycap, search_bar};
use crate::clipboard::view::{DIM, TEXT};
use crate::icons::{Icon, icon};
use crate::sheen;
use model::calc::history::Past;

/// The launcher row that opens the history.
pub(crate) const ID: &str = "breve:calculator-history";

/// The history page's search and selection.
pub(super) struct Shelf {
    query: String,
    selected: usize,
    scroll: ScrollHandle,
}

impl Palette {
    /// Turn to the history page.
    pub(super) fn show_history(&mut self, cx: &mut Context<Self>) {
        self.panel = None;
        self.page = Page::History(Box::new(Shelf {
            query: String::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
        }));
        cx.notify();
    }

    fn shelf(&self) -> Option<&Shelf> {
        match &self.page {
            Page::History(shelf) => Some(shelf),
            Page::List | Page::Emoji(_) | Page::Snippets(_) | Page::Files(_) => None,
        }
    }

    fn shelf_mut(&mut self) -> Option<&mut Shelf> {
        match &mut self.page {
            Page::History(shelf) => Some(shelf),
            Page::List | Page::Emoji(_) | Page::Snippets(_) | Page::Files(_) => None,
        }
    }

    fn listed_history(&self) -> Vec<Past> {
        let query = self.shelf().map_or("", |shelf| shelf.query.as_str());
        store::calculations()
            .matching(query)
            .into_iter()
            .cloned()
            .collect()
    }

    /// Copy the answer at `at` and fold, or with `reuse` search its question again.
    fn choose_past(&mut self, at: usize, reuse: bool, cx: &mut Context<Self>) {
        let Some(past) = self.listed_history().into_iter().nth(at) else {
            return;
        };
        if reuse {
            self.leave_page(cx);
            self.query = past.question;
            self.selected = 0;
            self.refilter(cx, false);
            return;
        }
        store::record_calculation(&past.question, &past.answer, now());
        cx.write_clipboard(
            ClipboardKind::Standard,
            ClipboardItem::new_string(past.answer),
        );
        self.fold(cx, true);
    }

    pub(super) fn on_history_key(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        let ctrl = key.modifiers.control;
        let command = ctrl || key.modifiers.alt || key.modifiers.platform;
        let listed = self.listed_history();
        let count = listed.len();
        let Some(shelf) = self.shelf_mut() else {
            return;
        };
        let selected = shelf.selected;
        match key.key.as_str() {
            "escape" => return self.leave_page(cx),
            "enter" => return self.choose_past(selected, ctrl, cx),
            "backspace" if ctrl => {
                if let Some(past) = listed.get(selected) {
                    store::forget_calculation(&past.question);
                }
            }
            "up" => shelf.selected = selected.saturating_sub(1),
            "down" => shelf.selected = (selected + 1).min(count.saturating_sub(1)),
            "backspace" => {
                shelf.query.pop();
                shelf.selected = 0;
            }
            "space" if !command => {
                shelf.query.push(' ');
                shelf.selected = 0;
            }
            _ => match key.key_char.as_deref() {
                Some(typed) if !command && !typed.chars().any(char::is_control) => {
                    shelf.query.push_str(typed);
                    shelf.selected = 0;
                }
                _ => return,
            },
        }
        if let Some(shelf) = self.shelf() {
            shelf.scroll.scroll_to_item(shelf.selected);
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn history_page(&mut self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let Some(shelf) = self.shelf() else {
            return [div().into_any_element(), div().into_any_element()];
        };
        let back = div()
            .id("history-back")
            .size(px(26.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .bg(rgba(SOFT))
            .hover(|back| back.bg(rgba(KEYCAP)))
            .child(icon(Icon::ChevronLeft, 16.0, rgba(DIM)))
            .on_click(cx.listener(|this, _, _, cx| this.leave_page(cx)))
            .into_any_element();
        let search = search_bar(&shelf.query, "Search calculations\u{2026}", Some(back));
        let selected = shelf.selected;
        let scroll = shelf.scroll.clone();
        let listed = self.listed_history();
        let rows: Vec<AnyElement> = listed
            .iter()
            .enumerate()
            .map(|(at, past)| past_row(at, past, at == selected, cx))
            .collect();
        let list = match rows.is_empty() {
            true => div()
                .h(px(LIST))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.0))
                .text_color(rgba(MUTED))
                .child("No calculations yet: copy an answer to keep it here")
                .into_any_element(),
            false => div()
                .id("history")
                .h(px(LIST))
                .px(px(8.0))
                .pt(px(6.0))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .children(rows)
                .into_any_element(),
        };
        let body = div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(list)
            .child(footer(!listed.is_empty(), cx))
            .into_any_element();
        [search.into_any_element(), body]
    }
}

fn past_row(at: usize, past: &Past, selected: bool, cx: &mut Context<Palette>) -> AnyElement {
    div()
        .id(("past", at))
        .h(px(ROW))
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(12.0))
        .rounded(px(sheen::ROW_RADIUS))
        .when(selected, |row| row.bg(rgba(SELECT)))
        .child(
            div()
                .w(px(330.0))
                .line_clamp(1)
                .text_ellipsis()
                .text_size(px(15.0))
                .text_color(rgba(DIM))
                .child(SharedString::from(past.question.clone())),
        )
        .child(div().text_color(rgba(MUTED)).child("\u{2192}"))
        .child(
            div()
                .flex_1()
                .line_clamp(1)
                .text_ellipsis()
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgba(TEXT))
                .child(SharedString::from(past.answer.clone())),
        )
        .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
            if let Some(shelf) = this.shelf_mut()
                && shelf.selected != at
            {
                shelf.selected = at;
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, _, _, cx| this.choose_past(at, false, cx)))
        .into_any_element()
}

fn footer(any: bool, cx: &mut Context<Palette>) -> Div {
    let action = |id: &'static str, label: &'static str, keys: &[&'static str]| {
        div()
            .id(id)
            .h_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .pl(px(12.0))
            .pr(px(7.0))
            .rounded_full()
            .when(!any, |action| action.opacity(0.4))
            .hover(|action| action.bg(rgba(KEYCAP)))
            .child(label)
            .children(keys.iter().map(|key| keycap(*key)))
    };
    let selected = |this: &Palette| this.shelf().map_or(0, |shelf| shelf.selected);
    let copy = action("history-copy", "Copy Answer", &["\u{21b5}"])
        .font_weight(FontWeight::SEMIBOLD)
        .on_click(cx.listener(move |this, _, _, cx| this.choose_past(selected(this), false, cx)));
    let reuse = action("history-reuse", "Use Question", &["Ctrl", "\u{21b5}"])
        .on_click(cx.listener(move |this, _, _, cx| this.choose_past(selected(this), true, cx)));
    div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .h(px(FOOTER))
        .flex()
        .items_center()
        .justify_end()
        .px(px(12.0))
        .child(
            div()
                .h(px(32.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(rgba(SOFT))
                .text_size(px(13.0))
                .child(copy)
                .child(div().w(px(1.0)).h(px(18.0)).bg(rgba(KEYCAP)))
                .child(reuse),
        )
}
