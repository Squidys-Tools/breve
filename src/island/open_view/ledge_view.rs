//! The ledge's page, after Droppy's File Tray: a row of round icon buttons over the chips. The
//! select button on the left starts picking, and once chips are picked brings out what acts on
//! them; the buttons on the right act on the picked chips, or on the whole ledge when none are.

use std::path::PathBuf;

use gpui::{
    ClickEvent, Context, Div, MouseButton, MouseDownEvent, Stateful, div, prelude::*, px, rgba,
};

use crate::frame::OPEN;
use crate::icons::{Icon, icon};
use crate::island::chip::{self, ACCENT, CHIP};
use crate::island::open_view::ledge_strip::ROW;
use crate::{Island, os};
use model::ledge::{Item, Kind};

/// A header button, round.
const BUTTON: f32 = 28.0;
const PAD: f32 = 10.0;

/// What a header button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Select,
    Compress,
    ShowInFolder,
    Transform,
    Stash,
    Remove,
}

impl Button {
    fn icon(self) -> Icon {
        match self {
            Button::Select => Icon::CheckCircle,
            Button::Compress => Icon::Archive,
            Button::ShowInFolder => Icon::FolderExport,
            Button::Transform => Icon::Convert,
            Button::Stash => Icon::Stash,
            Button::Remove => Icon::Delete,
        }
    }
}

impl Island {
    /// The header's buttons and the chips, or the hint when the ledge is empty.
    pub(in crate::island) fn ledge_section(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let picking = self.ledge.is_picking();
        let picked = !self.ledge.selection().is_empty();
        let targets = self.ledge.picked_or_all();
        let empty = self.ledge.is_empty();
        let leaving = self.pager.chips.row().leaving();
        // The buttons stay as they are while the last files leave under them.
        let has_files = targets.iter().any(|item| item.kind == Kind::File)
            || (empty && leaving.iter().any(|chip| chip.item().kind == Kind::File));
        let mut left = vec![self.button(Button::Select, picking, cx)];
        if picked {
            left.push(self.button(Button::Compress, false, cx));
            left.push(self.button(Button::ShowInFolder, false, cx));
        }
        let mut right = Vec::new();
        if has_files {
            right.push(self.button(Button::Transform, false, cx));
        }
        right.push(self.button(Button::Stash, false, cx));
        right.push(self.button(Button::Remove, false, cx));
        let row = |buttons: Vec<Stateful<Div>>| div().flex().gap(px(6.0)).children(buttons);
        let (files, hint) = self.pager.chips.shown();
        // An empty ledge has nothing for the buttons to act on, but keeps their room, so the last files
        // leave from where they were.
        let header = div()
            .w_full()
            .h(px(BUTTON))
            .flex_shrink_0()
            .when(files > 0.0, |header| {
                header
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .relative()
                    .opacity(files)
                    .children(self.ledge_dots(cx))
                    .child(row(left))
                    .child(row(right))
            });
        let hint = (hint > 0.0).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .opacity(hint)
                .text_sm()
                .text_color(rgba(0xffffff99))
                .child(icon(Icon::Download, 24.0, rgba(0xffffff80)))
                .child("Drop files here")
        });

        let (_, h) = OPEN;
        div()
            .id("ledge")
            .relative()
            .w_full()
            .h(px(h))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .px(px(PAD))
            .pt(px(PAD))
            .gap(px(6.0))
            .children(hint)
            .child(header)
            .child(self.chips(cx))
            // A chip's click stops here; one anywhere else on the ledge lets the selection go.
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                if this.ledge.is_picking() {
                    this.ledge.deselect();
                    cx.notify();
                }
            }))
    }

    /// The chips in a row that turns a page at a time, those on their way out under the rest.
    fn chips(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let row = self.pager.chips.row();
        let leaving = row.leaving().iter().map(|chip| self.leaving_chip(chip));
        let here: Vec<_> = (row.here().iter().enumerate())
            .map(|(index, chip)| self.chip(index, chip, cx))
            .collect();
        div()
            .id("chips")
            .relative()
            .w(px(ROW))
            .h(px(CHIP.1))
            .flex_shrink_0()
            .overflow_hidden()
            .on_scroll(cx.listener(Self::scroll_chips))
            .children(leaving)
            .children(here)
    }

    /// A round icon button in the header; `on` lights it in the accent (the select button while
    /// picking).
    fn button(&self, button: Button, on: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let color = if on { 0x5eb0ffff } else { 0xffffffd9 };
        crate::controls::round_in(
            ("ledge-button", button as usize),
            button.icon(),
            BUTTON,
            16.0,
            rgba(color),
        )
        .when(on, |lit| lit.bg(rgba(ACCENT << 8 | 0x38)))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _: &MouseDownEvent, _window, cx| cx.stop_propagation()),
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            cx.stop_propagation();
            this.ledge_button(button, cx);
        }))
    }

    fn ledge_button(&mut self, button: Button, cx: &mut Context<Self>) {
        // The last files are on their way out, and the buttons with them.
        if self.ledge.is_empty() {
            return;
        }
        let targets = self.ledge.picked_or_all();
        let paths = |items: &[Item]| -> Vec<PathBuf> {
            items.iter().map(|item| item.path.clone()).collect()
        };
        match button {
            Button::Select => self.ledge.toggle_picking(),
            Button::Compress => chip::zip(paths(&targets), cx, |this: &mut Self, zip, cx| {
                this.add_paths(vec![zip], cx);
            }),
            Button::ShowInFolder => {
                if let Some(first) = targets.into_iter().next() {
                    chip::show_in_folder(first.path);
                }
            }
            Button::Transform => {
                let files: Vec<Item> = (targets.into_iter())
                    .filter(|item| item.kind == Kind::File)
                    .collect();
                let island = cx.entity();
                crate::transform::open(cx, &island, paths(&files));
            }
            Button::Stash => {
                if let Some(stash) = self.stash.clone() {
                    self.take_off_ledge(&targets, cx);
                    let paths = paths(&targets);
                    let below = self.hwnd.and_then(os::window_rect).map(|r| r.bottom);
                    stash.update(cx, |stash, cx| stash.take(paths, below, cx));
                }
            }
            Button::Remove => self.take_off_ledge(&targets, cx),
        }
        cx.notify();
    }

    fn take_off_ledge(&mut self, items: &[Item], cx: &mut Context<Self>) {
        for item in items {
            self.ledge.remove_path(&item.path);
        }
        // What was picked has gone: the bin must not go on to empty the rest.
        self.ledge.deselect();
        self.ledge_changed(cx);
    }
}
