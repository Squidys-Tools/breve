//! Drawing the launcher in the notch's own materials: the search field across the top, the
//! entries in sections under it, and a floating footer naming what Enter does. The list is
//! virtualized by hand: its rows and headers have fixed heights, so only what the scrolled
//! viewport can show is built, inside a full-height scrolling surface.

use std::time::Duration;

use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, MouseMoveEvent, MouseUpEvent, ObjectFit,
    SharedString, Window, div, img, prelude::*, px, rgba,
};

use super::assign::{badge, keycaps};
use super::commands;
use super::palette::{Item, Page, Palette};
use crate::clipboard::motion::{enter, fade_in};
use crate::clipboard::view::{DIM, TEXT};
use crate::icons::{Icon, icon};
use crate::{log, sheen};
use model::launcher::actions::{Action, primary};
use model::launcher::list::{Section, section_label};
use model::launcher::{Entry, Kind};

/// The launcher's body, and its bands, in logical pixels; the notch's ears are beside it.
pub const WIDTH: f32 = 720.0;
pub const HEIGHT: f32 = 484.0;
pub const SEARCH: f32 = 56.0;
pub const FOOTER: f32 = 48.0;
pub const ROW: f32 = 44.0;
pub const HEADER: f32 = 28.0;
/// The list's height above the footer: one section header and eight rows.
pub const LIST: f32 = HEIGHT - SEARCH - FOOTER;
pub const ICON: f32 = 24.0;
const INSET: f32 = 8.0;
const ROW_WIDTH: f32 = WIDTH - 2.0 * INSET;
const ROW_RADIUS: f32 = 12.0;
const ROW_PAD: f32 = 10.0;
const GAP: f32 = 12.0;
const KIND: f32 = 82.0;
const NAME: f32 = ROW_WIDTH - 2.0 * ROW_PAD - ICON - 3.0 * GAP - KIND;
/// The room beside a name for an entry's alias and its shortcut's keys.
const ALIAS: f32 = 170.0;
const SHORTCUT: f32 = 180.0;
/// White at 8%, for selected rows and the footer's controls.
pub(super) const SOFT: u32 = 0xffffff14;
/// White at 12%, for keycaps and the panel's search field.
pub(super) const KEYCAP: u32 = 0xffffff1f;
/// White at 45%, for the search icon, kind labels and empty states.
pub(super) const MUTED: u32 = 0xffffff73;
/// White at 50%, for section headers.
pub(super) const SECTION: u32 = 0xffffff80;
/// White at 40%, for placeholders.
const PLACEHOLDER: u32 = 0xffffff66;
const HAIRLINE: u32 = 0xffffff14;
const ROW_DELAY: Duration = Duration::from_millis(60);

/// A key, as a small rounded cap.
pub(super) fn keycap(label: impl Into<SharedString>) -> Div {
    div()
        .h(px(20.0))
        .min_w(px(20.0))
        .px(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.0))
        .bg(rgba(KEYCAP))
        .text_size(px(11.0))
        .text_color(rgba(TEXT))
        .child(label.into())
}

impl Palette {
    pub(super) fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.log_first_render();
        self.step(window, cx);
        let height = self.height.value;
        self.frame
            .sync(WIDTH, height, 0.0, window.scale_factor(), false, cx);
        let viewport = window.viewport_size();
        // Laid out at its full height and revealed as the notch grows, fading in with it.
        let shown = (height / HEIGHT).clamp(0.0, 1.0);
        let palette = div()
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .flex_none()
            .flex()
            .flex_col()
            .opacity(shown)
            .text_color(rgba(TEXT))
            .text_size(px(13.0))
            .children(self.page(cx))
            .children(self.panel_layer(cx))
            .children(self.assign_layer(cx));
        let content = div()
            .size_full()
            .overflow_hidden()
            .child(palette)
            .into_any_element();
        div()
            .id("launcher")
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Palette::on_key))
            .children(self.frame.draw(viewport, HEIGHT, content, None))
    }

    /// The first render after opening: how long the launcher took to show.
    pub(super) fn log_first_render(&mut self) {
        if self.logged_first_render {
            return;
        }
        self.logged_first_render = true;
        log(&format!(
            "launcher first render {:?}",
            self.opened_at.elapsed()
        ));
    }

    /// The search field and what is under it: the list, or a page in its place.
    fn page(&mut self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        match self.page {
            Page::List => {}
            Page::Emoji(_) => return self.emoji_page(cx),
            Page::History(_) => return self.history_page(cx),
            Page::Snippets(_) => return self.snippets_page(cx),
            Page::Files(_) => return self.files_page(cx),
        }
        let search = search_bar(
            &self.query,
            "Search for apps, commands and files\u{2026}",
            None,
        );
        [search.into_any_element(), self.body(cx)]
    }
}

/// The search field across the top, with `leading` before the search icon.
pub(super) fn search_bar(
    query: &str,
    placeholder: &'static str,
    leading: Option<AnyElement>,
) -> Div {
    let field = if query.is_empty() {
        div().text_color(rgba(PLACEHOLDER)).child(placeholder)
    } else {
        div().child(format!("{query}\u{258f}"))
    };
    div()
        .h(px(SEARCH))
        .flex_none()
        .relative()
        .child(
            div()
                .h_full()
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(16.0))
                .children(leading)
                .child(icon(Icon::Search, 18.0, rgba(MUTED)))
                .child(div().flex_1().text_size(px(18.0)).child(field)),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left(px(16.0))
                .right(px(16.0))
                .h(px(1.0))
                .bg(rgba(HAIRLINE)),
        )
}

impl Palette {
    /// The row's picture: an app's shell icon once it arrives, a placeholder meanwhile; breve's
    /// own commands and pages get their glyphs.
    fn row_icon(&self, entry: &Entry) -> AnyElement {
        match entry.kind {
            Kind::Command | Kind::Page => div()
                .size(px(ICON))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(commands::icon(&entry.id), 17.0, rgba(DIM)))
                .into_any_element(),
            Kind::File => div().into_any_element(),
            Kind::App => {
                let size = (ICON * self.scale).round().max(1.0) as u32;
                match self.icons.get(&entry.id, size) {
                    Some(image) => img(image)
                        .size(px(ICON))
                        .rounded(px(6.0))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element(),
                    None => div()
                        .size(px(ICON))
                        .rounded(px(6.0))
                        .bg(rgba(SOFT))
                        .into_any_element(),
                }
            }
        }
    }

    fn row(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        if self.is_answer(at) {
            return self.answer_card(at, cx);
        }
        if self.file_at(at).is_some() {
            return self.file_row(at, cx);
        }
        let Some(entry) = self.entry(at) else {
            return div().into_any_element();
        };
        let selected = at == self.selected;
        let alias = self.bindings.alias(&entry.id);
        let shortcut = self.shortcuts.get(&entry.id);
        // Dimmed while another app has its keys.
        let refused = shortcut.is_some() && Self::shortcut_refused(&entry.id);
        let beside = alias.map_or(0.0, |_| ALIAS) + shortcut.map_or(0.0, |_| SHORTCUT);
        let row = div()
            .id(("row", at))
            .size_full()
            .flex()
            .items_center()
            .gap(px(GAP))
            .px(px(ROW_PAD))
            .rounded(px(ROW_RADIUS))
            .when(!selected, |row| row.hover(|row| row.bg(rgba(SOFT))))
            .child(
                div()
                    .size(px(ICON))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.row_icon(entry)),
            )
            .child(
                // One wrapped line at a set width: GPUI's no-wrap measure predates the row's.
                div()
                    .w(px(NAME - beside))
                    .line_clamp(1)
                    .text_ellipsis()
                    .text_size(px(15.0))
                    .child(SharedString::from(entry.name.clone())),
            )
            .child(
                (div().w(px(beside)).flex_none().flex().items_center())
                    .justify_end()
                    .gap(px(8.0))
                    .children(alias.map(badge))
                    .children(shortcut.map(|shortcut| {
                        keycaps(*shortcut).when(refused, |keys| keys.opacity(0.4))
                    })),
            )
            .child(
                div()
                    .w(px(KIND))
                    .flex_none()
                    .text_right()
                    .text_size(px(13.0))
                    .text_color(rgba(MUTED))
                    .child(entry.kind.label()),
            )
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                this.hover_row(at, cx);
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.click(at, window, cx);
            }))
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseUpEvent, _, cx| this.open_panel(at, cx)),
            );
        row.into_any_element()
    }

    fn header(section: Section) -> AnyElement {
        div()
            .h_full()
            .flex()
            .items_end()
            .pb(px(4.0))
            .pl(px(16.0))
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgba(SECTION))
            .justify_between()
            .pr(px(14.0))
            .child(section_label(section))
            .when(section == Section::Files, |header| {
                header.child(keycap("Tab"))
            })
            .into_any_element()
    }

    fn highlight(&self) -> Div {
        let (top, height) = sheen::trailing(&self.cursor, self.row_height(self.selected));
        (div().absolute().top(px(top)).left(px(INSET)))
            .w(px(ROW_WIDTH))
            .h(px(height))
    }

    /// The scrolling list. Only the flattened items in or near the viewport become elements;
    /// the surface itself is the whole list's height, so the scrollbar and wheel behavior are
    /// the same as if every row had been built.
    fn list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let range = self.visible_items(2);
        self.fetch_icons(range.clone(), cx);
        let mut children = Vec::new();
        if !self.rows.is_empty() {
            let highlight = self.highlight().rounded(px(ROW_RADIUS)).bg(rgba(SOFT));
            children.push(fade_in(highlight, "highlight", ROW_DELAY).into_any_element());
        }
        for item_index in range {
            let Some(&top) = self.tops.get(item_index) else {
                continue;
            };
            match self.items[item_index] {
                Item::Header(section) => {
                    let header = div()
                        .absolute()
                        .top(px(top))
                        .left_0()
                        .w_full()
                        .h(px(HEADER))
                        .child(Self::header(section));
                    children.push(header.into_any_element());
                }
                Item::Row(at) => {
                    let row = div()
                        .absolute()
                        .top(px(top))
                        .left(px(INSET))
                        .w(px(ROW_WIDTH))
                        .h(px(self.row_height(at)))
                        .child(self.row(at, cx));
                    children.push(row.into_any_element());
                }
            }
        }
        if !self.rows.is_empty() {
            let lens = self.highlight().child(sheen::row_lens(ROW_RADIUS));
            children.push(fade_in(lens, "lens", ROW_DELAY).into_any_element());
        }
        // The list stops above the footer, so its pill never sits on a row.
        let content_height = self.rows_height();
        div()
            .id("rows")
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(LIST))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(content_height.max(1.0)))
                    .children(children),
            )
            .into_any_element()
    }

    fn empty(&self) -> AnyElement {
        let note = div()
            .text_size(px(14.0))
            .text_color(rgba(MUTED))
            .child("No results");
        div()
            .h(px(LIST))
            .flex()
            .items_center()
            .justify_center()
            .child(enter(note, "empty", Duration::ZERO, 4.0))
            .into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let entry = self.entry(self.selected);
        let answer = self.is_answer(self.selected);
        let has_entry = entry.is_some() || answer;
        let open_label = match entry {
            None if answer => Action::CopyAnswer.label(&[]).to_owned().into(),
            Some(entry) => match entry.kind {
                Kind::Page => SharedString::from(format!("Open {}", entry.name)),
                Kind::App | Kind::Command | Kind::File => {
                    primary(entry.kind).label(&entry.quick).to_owned().into()
                }
            },
            None => SharedString::from("Open Application"),
        };
        let settings = div()
            .id("settings")
            .size(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(rgba(SOFT))
            .hover(|button| button.bg(rgba(KEYCAP)))
            .active(|button| button.opacity(0.7))
            .text_size(px(16.0))
            .text_color(rgba(DIM))
            .child("\u{2261}")
            .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx)));
        let open = div()
            .id("open")
            .h_full()
            .flex()
            .items_center()
            .gap(px(7.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .rounded_full()
            .font_weight(FontWeight::SEMIBOLD)
            .when(!has_entry, |open| open.opacity(0.4))
            .when(has_entry, |open| {
                open.hover(|open| open.bg(rgba(KEYCAP)))
                    .active(|open| open.opacity(0.75))
            })
            .child(open_label)
            .child(keycap("\u{21b5}"))
            .on_click(cx.listener(|this, _, window, cx| {
                this.activate(this.selected, false, window, cx);
            }));
        let actions_open = self.panel.is_some();
        let actions = div()
            .id("actions")
            .h_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .pl(px(10.0))
            .pr(px(6.0))
            .rounded_full()
            .when(actions_open, |actions| actions.bg(rgba(KEYCAP)))
            .when(!actions_open, |actions| {
                actions
                    .hover(|actions| actions.bg(rgba(KEYCAP)))
                    .active(|actions| actions.opacity(0.75))
            })
            .child("Actions")
            .child(keycap("Ctrl"))
            .child(keycap("K"))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.panel.is_some() {
                    this.close_panel(cx);
                } else {
                    this.open_panel(this.selected, cx);
                }
            }));
        let pill = div()
            .h(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .rounded_full()
            .bg(rgba(SOFT))
            .text_size(px(13.0))
            .child(open)
            .child(div().w(px(1.0)).h(px(18.0)).bg(rgba(KEYCAP)))
            .child(actions);
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(FOOTER))
            .flex()
            .items_center()
            .px(px(12.0))
            .child(settings)
            .child(div().flex_1())
            .child(pill)
    }

    fn body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let list = if self.rows.is_empty() {
            self.empty()
        } else {
            self.list(cx)
        };
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(list)
            .child(self.footer(cx))
            .into_any_element()
    }
}
