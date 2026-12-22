//! Drawing the tray icon's menu: Droppy's menu-bar menu, rows of a fixed height
//! with a gutter for an icon or a check, a highlight that follows the pointer and the arrows,
//! and greyed rows that can't be chosen.

use std::sync::Arc;

use gpui::{
    AnyElement, Context, Div, Hsla, ObjectFit, RenderImage, SharedString, Stateful, Window, div,
    img, prelude::*, px, rgb, rgba,
};

use super::lines::{GAP, HEADER, HEADER_ICON, Item, Line, PAD, ROW, WIDTH, height};
use super::menu::Menu;
use crate::icons::{self, Icon};
use crate::update;
use model::menu::shown;
use model::update::Nightly;

pub(crate) const TEXT: u32 = 0xffffffff;
const DIM: u32 = 0xffffff73;
/// A frosted highlight rather than an accent colour, so the row lifts out of the glass.
const SELECT: u32 = 0xffffff26;
const RULE: u32 = 0xffffff1a;
const GREEN: u32 = 0x34c759;
const ON_GREEN: u32 = 0x04210c;
const GUTTER: f32 = 15.0;
/// The labels' size.
pub(crate) const LABEL: f32 = 12.5;
/// What a row has beside its label.
#[cfg(target_os = "linux")]
pub(crate) const BESIDE: f32 = GUTTER + 9.0 + 8.0 + 10.0;

/// One row: the gutter, the label, and what sits at its right end.
pub(crate) fn row(
    id: SharedString,
    highlighted: bool,
    enabled: bool,
    gutter: Option<AnyElement>,
    label: &str,
    detail: Option<AnyElement>,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(ROW))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(9.0))
        .pl(px(8.0))
        .pr(px(10.0))
        .rounded(px(7.0))
        .when(highlighted, |row| row.bg(rgba(SELECT)))
        .when(!enabled, |row| row.opacity(0.35))
        .child(
            div()
                .w(px(GUTTER))
                .flex_none()
                .flex()
                .justify_center()
                .children(gutter),
        )
        .child(div().flex_1().child(shown(label)))
        .children(detail)
}

fn detail(text: String, highlighted: bool) -> AnyElement {
    let color = if highlighted {
        rgba(0xffffffd9)
    } else {
        rgba(DIM)
    };
    div()
        .text_size(px(11.5))
        .text_color(color)
        .child(text)
        .into_any_element()
}

pub(crate) fn glyph(icon: Icon, color: impl Into<Hsla>) -> AnyElement {
    icons::icon(icon, 15.0, color).into_any_element()
}

fn files(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 file".into()),
        n => Some(format!("{n} files")),
    }
}

/// The app's icon, its name and build, and the update's pill when one is waiting.
fn header(icon: Option<Arc<RenderImage>>, cx: &mut Context<Menu>) -> impl IntoElement + use<> {
    let tile = div()
        .size(px(HEADER_ICON))
        .flex_none()
        .children(icon.map(|icon| {
            img(icon)
                .size_full()
                .object_fit(ObjectFit::Fill)
                .into_any_element()
        }));
    let build = match Nightly::parse(update::VERSION) {
        Some(nightly) => nightly.short(),
        None => update::VERSION.into(),
    };
    let pill = update::ready().map(|version| {
        div()
            .id("update-pill")
            .ml_auto()
            .px(px(9.0))
            .py(px(2.0))
            .rounded_full()
            .bg(rgb(GREEN))
            .text_color(rgb(ON_GREEN))
            .text_size(px(10.5))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child("Update")
            .on_click(cx.listener(move |menu, _, _, cx| menu.choose(Item::Update(version), cx)))
    });
    div()
        .h(px(HEADER))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(8.0))
        .child(tile)
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("Breve"),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgba(0xffffff80))
                        .child(build),
                ),
        )
        .children(pill)
}

pub(crate) fn gap() -> Div {
    div()
        .h(px(GAP))
        .flex_none()
        .flex()
        .items_center()
        .px(px(8.0))
        .child(div().h(px(1.0)).w_full().bg(rgba(RULE)))
}

impl Menu {
    fn line(&self, at: usize, line: Line, cx: &mut Context<Self>) -> AnyElement {
        let item = match line {
            Line::Header => return header(self.icon.clone(), cx).into_any_element(),
            Line::Gap => return gap().into_any_element(),
            Line::Item(item) => item,
        };
        let enabled = self.enabled(item);
        let lit = enabled && self.highlight == Some(at);
        let icon_color = if lit { rgb(0xffffff) } else { rgba(0xffffffd9) };
        let gutter = match item {
            Item::Show => Some(glyph(Icon::Tray, icon_color)),
            Item::Stash => Some(glyph(Icon::Inbox, icon_color)),
            Item::Player(_) => Some(glyph(Icon::Open, icon_color)),
            Item::Clipboard => Some(glyph(Icon::Copy, icon_color)),
            Item::Launcher => Some(glyph(Icon::Search, icon_color)),
            Item::Lock => Some(glyph(Icon::Lock, icon_color)),
            Item::Update(_) => Some(glyph(Icon::Download, rgb(GREEN))),
            Item::Kit(at) => (self.kits.get(at)).map(|(_, line)| glyph(line.icon, icon_color)),
            Item::CheckUpdates | Item::Settings | Item::Quit => None,
        };
        let right = match item {
            Item::Show => files(self.counts.ledge).map(|text| detail(text, lit)),
            Item::Stash => files(self.counts.stash).map(|text| detail(text, lit)),
            // Wayland gives no global hotkey yet.
            Item::Clipboard => cfg!(windows).then(|| detail("Ctrl+Alt+V".into(), lit)),
            Item::Launcher => Some(detail(self.counts.launcher.clone(), lit)),
            Item::Update(version) => Some(detail(version.short(), lit)),
            Item::Player(_)
            | Item::Lock
            | Item::Settings
            | Item::Kit(_)
            | Item::CheckUpdates
            | Item::Quit => None,
        };
        let row = row(
            SharedString::from(format!("item-{at}")),
            lit,
            enabled,
            gutter,
            self.label(item),
            right,
        );
        if !enabled {
            return row.into_any_element();
        }
        row.on_hover(cx.listener(move |menu, hovered: &bool, _, cx| menu.hover(at, *hovered, cx)))
            .on_click(cx.listener(move |menu, _, _, cx| menu.choose(item, cx)))
            .into_any_element()
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tall = height(&self.lines);
        self.frame
            .sync(WIDTH, tall, 0.0, window.scale_factor(), false, cx);
        let viewport = window.viewport_size();
        let lines: Vec<AnyElement> = (self.lines.clone().into_iter().enumerate())
            .map(|(at, line)| self.line(at, line, cx))
            .collect();
        let content = div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(PAD))
            .children(lines)
            .into_any_element();
        div()
            .id("menu")
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .text_color(rgba(TEXT))
            .text_size(px(LABEL))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Menu::on_key))
            .children(self.frame.draw(viewport, tall, content, None))
    }
}
