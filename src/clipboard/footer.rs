//! The palette's bottom band: where the selection is, or how many are marked, and what Enter and
//! Ctrl+K do.

use gpui::{Context, Div, div, img, prelude::*, px};

use super::palette::Palette;
use super::view::SMALL_ICON;
use crate::controls::{action, footer, held, main_action, note};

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
        let pointed_at = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .children(target_icon.map(|image| img(image).size(px(SMALL_ICON)).flex_none()))
            .child(label);
        let paste = main_action("paste", pointed_at, &["Enter"], has_entry).on_click(
            cx.listener(|this, _, window, cx| this.take(this.selected, true, window, cx)),
        );
        let actions = action("actions", "Actions", &["Ctrl", "K"], has_entry)
            .when(self.panel.is_some(), held)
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
        footer(note(count), [paste, actions])
    }
}
