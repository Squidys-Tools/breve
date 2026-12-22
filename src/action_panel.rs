//! The actions panel the clipboard palette and the launcher share (Ctrl+K, the footer's Actions, a
//! right-click): what can be done with the selected row, drawn in the window itself rather than as
//! a native menu, so it never takes the focus away. It has a search of its own; arrows choose,
//! Enter runs, Esc clears the search and then closes, and a click outside closes it.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, Div, FontWeight, Keystroke, ScrollHandle, SharedString,
    Stateful, div, prelude::*, px, rgba,
};

use crate::clipboard::motion::ease_out;
use crate::clipboard::view::{DIM, FAINT, TEXT};
use model::menu::step;

const ROW: f32 = 34.0;
const PAD: f32 = 6.0;
/// Darker than the window's glass, so the panel lifts off what it covers.
const FILL: u32 = 0x161618f7;
/// The panel rises out of the footer's Actions as it opens.
const OPEN: Duration = Duration::from_millis(160);
const RISE: f32 = 8.0;

/// How the panel fits the window it opens in.
pub struct Look {
    pub width: f32,
    pub footer: f32,
    pub radius: f32,
    /// The most rows it shows; more scroll.
    pub rows: usize,
    /// Rows and the search field as pills, or with small corners.
    pub pills: bool,
    pub lit: u32,
    pub title: u32,
    pub field: u32,
}

/// The open panel: whose actions, what its search says, and which row is highlighted.
pub struct Panel<Id> {
    pub id: Id,
    query: String,
    highlight: Option<usize>,
    scroll: ScrollHandle,
}

/// What a key pressed over the panel asks for.
pub enum Key {
    Close,
    Run(usize),
    /// The panel changed; the key goes no further.
    Handled,
    Ignored,
}

impl<Id> Panel<Id> {
    pub fn new(id: Id) -> Self {
        Panel {
            id,
            query: String::new(),
            highlight: Some(0),
            scroll: ScrollHandle::new(),
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn lit(&self, row: usize) -> bool {
        self.highlight == Some(row)
    }

    pub fn hover(&mut self, row: usize) {
        self.highlight = Some(row);
    }

    /// A key pressed while the panel is open, over `listed` rows.
    pub fn key(&mut self, key: &Keystroke, listed: usize) -> Key {
        let ctrl = key.modifiers.control;
        let command = ctrl || key.modifiers.alt || key.modifiers.platform;
        let altgr = ctrl && key.modifiers.alt && !key.modifiers.platform;
        match key.key.as_str() {
            "escape" if !self.query.is_empty() => self.query.clear(),
            "escape" => return Key::Close,
            "k" if ctrl => return Key::Close,
            "enter" => {
                return match self.highlight.filter(|row| *row < listed) {
                    Some(row) => Key::Run(row),
                    None => Key::Ignored,
                };
            }
            "up" | "down" => {
                self.highlight = step(&vec![true; listed], self.highlight, key.key == "down");
                if let Some(row) = self.highlight {
                    self.scroll.scroll_to_item(row);
                }
            }
            "backspace" => {
                self.edit(|query| {
                    query.pop();
                });
            }
            "space" if !command => self.edit(|query| query.push(' ')),
            _ => match key.key_char.as_deref() {
                Some(typed) if (!command || altgr) && !typed.chars().any(char::is_control) => {
                    self.edit(|query| query.push_str(typed));
                }
                _ => return Key::Ignored,
            },
        }
        Key::Handled
    }

    fn edit(&mut self, change: impl FnOnce(&mut String)) {
        change(&mut self.query);
        self.highlight = Some(0);
        self.scroll.scroll_to_item(0);
    }
}

/// One action's row: its label and its keys. The caller adds hover and click.
pub fn row(
    at: usize,
    label: impl IntoElement,
    keys: impl IntoIterator<Item = Div>,
    lit: bool,
    look: &Look,
) -> Stateful<Div> {
    let row = div()
        .id(("action", at))
        .h(px(ROW))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.0))
        .pl(px(12.0))
        .pr(px(7.0))
        .when(lit, |row| row.bg(rgba(look.lit)))
        .child(div().flex_1().line_clamp(1).text_ellipsis().child(label))
        .child(div().flex().gap(px(3.0)).children(keys));
    match look.pills {
        true => row.rounded_full(),
        false => row.rounded(px(10.0)),
    }
}

/// The panel over the bottom right of the window, titled `title`, inside a layer that covers the
/// window. The caller closes the panel on a mouse down on the layer.
pub fn layer<Id>(
    look: &Look,
    title: SharedString,
    panel: &Panel<Id>,
    rows: Vec<AnyElement>,
) -> Stateful<Div> {
    let empty = rows.is_empty().then(|| {
        div()
            .h(px(ROW))
            .flex()
            .items_center()
            .px(px(10.0))
            .text_color(rgba(DIM))
            .child("No matching actions")
    });
    let search = match panel.query.is_empty() {
        true => div().text_color(rgba(FAINT)).child("Search for actions"),
        false => div().child(format!("{}\u{258f}", panel.query)),
    };
    let list = div()
        .id("actions")
        .flex()
        .flex_col()
        .max_h(px(ROW * look.rows as f32))
        .overflow_y_scroll()
        .track_scroll(&panel.scroll)
        .children(rows)
        .children(empty);
    card(look, title, [list.into_any_element(), field(look, search)])
}

/// The panel's field, at its foot.
pub fn field(look: &Look, content: impl IntoElement) -> AnyElement {
    let field = div()
        .mt(px(6.0))
        .h(px(34.0))
        .flex()
        .items_center()
        .px(px(14.0))
        .bg(rgba(look.field))
        .child(content);
    match look.pills {
        true => field.rounded_full(),
        false => field.rounded(px(10.0)),
    }
    .into_any_element()
}

/// A card where the panel sits, titled `title`, inside a layer that covers the window.
pub fn card(
    look: &Look,
    title: SharedString,
    content: impl IntoIterator<Item = AnyElement>,
) -> Stateful<Div> {
    let footer = look.footer;
    let card = div()
        .id("panel")
        .absolute()
        .right(px(12.0))
        .bottom(px(footer))
        .w(px(look.width))
        .flex()
        .flex_col()
        .p(px(PAD))
        .rounded(px(look.radius))
        .bg(rgba(FILL))
        .border_1()
        .border_color(rgba(0xffffff1f))
        .shadow_lg()
        .occlude()
        .text_size(px(13.0))
        .text_color(rgba(TEXT))
        .child(
            // One line at a set width; see the clipboard detail pane's values.
            div()
                .px(px(12.0))
                .py(px(6.0))
                .w(px(look.width - 2.0 * PAD))
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgba(look.title))
                .line_clamp(1)
                .text_ellipsis()
                .child(title),
        )
        .children(content);
    div()
        .id("panel-layer")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .block_mouse_except_scroll()
        .child(
            card.with_animation("open", Animation::new(OPEN), move |card, t| {
                let shown = ease_out(t);
                card.bottom(px(footer - RISE * (1.0 - shown)))
                    .opacity(shown)
            }),
        )
}
