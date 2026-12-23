//! The palette's bottom band: where the selection is, or how many are marked, and what Enter and
//! Ctrl+K do.

use gpui::{Context, Div, FontWeight, div, img, prelude::*, px, rgb, rgba};

use super::palette::Palette;
use super::view::{DIM, FOOTER, FROST, ON_PILL, PILL, SELECT, SMALL_ICON, key};
use crate::icons::{Icon, icon};

impl Palette {
    pub(super) fn footer(&self, cx: &mut Context<Self>) -> Div {
        let target = self.target.as_deref();
        let paste_what = match self.marked.len() {
            0 => "Paste".to_string(),
            marked => format!("Paste {marked}"),
        };
        let label = match target.map(|exe| self.pictures.name(exe)) {
            Some(name) if !name.is_empty() => format!("{paste_what} to {name}"),
            Some(_) | None => paste_what,
        };
        let target_icon = target.and_then(|exe| self.pictures.get(exe, SMALL_ICON));
        let has_entry = self.entry(self.selected).is_some() || !self.marked.is_empty();
        let button = |id: &'static str| {
            div()
                .id(id)
                .h(px(30.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .pl(px(12.0))
                .pr(px(5.0))
                .rounded_full()
                .when(!has_entry, |button| button.opacity(0.4))
        };
        let paste = button("paste")
            .bg(rgb(PILL))
            .text_color(rgb(ON_PILL))
            .font_weight(FontWeight::SEMIBOLD)
            .when(has_entry, |button| {
                button.active(|button| button.opacity(0.8))
            })
            .children(target_icon.map(|image| img(image).size(px(SMALL_ICON)).flex_none()))
            .child(label)
            .child(
                key("\u{21b5}")
                    .bg(rgba(0x0000001a))
                    .text_color(rgb(ON_PILL)),
            )
            .on_click(
                cx.listener(|this, _, window, cx| this.take(this.selected, true, window, cx)),
            );
        let open = self.panel.is_some();
        let actions = button("actions")
            .bg(rgba(if open { SELECT } else { FROST }))
            .when(!open, |button| {
                button.hover(|button| button.bg(rgba(SELECT)))
            })
            .when(has_entry, |button| {
                button.active(|button| button.opacity(0.7))
            })
            .child("Actions")
            .child(div().flex().gap(px(3.0)).child(key("Ctrl")).child(key("K")))
            .on_click(cx.listener(|this, _, _, cx| match this.panel {
                Some(_) => this.close_panel(cx),
                None => this.open_panel(this.selected, cx),
            }));
        let count = match (self.note, self.marked.len(), self.shown.len()) {
            (Some(note), ..) => note.to_string(),
            (None, 0, 0) => "Clipboard".to_string(),
            (None, 0, all) => format!("{} of {all}", self.selected + 1),
            (None, marked, _) => format!("{marked} selected"),
        };
        div()
            .h(px(FOOTER))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .pl(px(20.0))
            .pr(px(12.0))
            .text_size(px(12.0))
            .child(icon(Icon::Copy, 14.0, rgba(DIM)))
            .child(div().flex_1().text_color(rgba(DIM)).child(count))
            .child(paste)
            .child(actions)
    }
}
