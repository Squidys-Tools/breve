//! The palette's actions panel (`crate::action_panel`): what can be done with the selected copy.

use gpui::{
    AnyElement, Context, KeyDownEvent, MouseButton, MouseDownEvent, Window, div, prelude::*, px,
    rgba,
};

use super::palette::Palette;
use super::view::{FAINT, FOOTER, SELECT, key};
use crate::action_panel::{self, Key, Look};
use model::clip_actions::{Action, actions};
use model::clip_kind::Kind;
use model::clip_list::title;

const RED: u32 = 0xff6961ff;
const LOOK: Look = Look {
    width: 300.0,
    footer: FOOTER,
    radius: 20.0,
    rows: 8,
    pills: true,
    lit: SELECT,
    title: FAINT,
    field: 0xffffff12,
};

pub type Panel = action_panel::Panel<u64>;

impl Palette {
    pub(super) fn open_panel(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(id) = self.entry(at).map(|e| e.id) else {
            return;
        };
        self.select(at, cx);
        self.panel = Some(Panel::new(id));
        cx.notify();
    }

    pub(super) fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.panel = None;
        cx.notify();
    }

    /// The panel's entry, where it is in the list, and the actions its search leaves.
    fn panel_actions(&self) -> Option<(usize, Vec<Action>)> {
        let panel = self.panel.as_ref()?;
        let at = self.position(panel.id)?;
        let entry = self.entry(at)?;
        let marked = self.mark_number(entry.id).is_some();
        Some((at, actions(entry.pinned, marked, panel.query())))
    }

    fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some((at, _)) = self.panel_actions() else {
            return self.close_panel(cx);
        };
        self.close_panel(cx);
        match action {
            Action::Paste => self.take(at, true, window, cx),
            Action::Copy => self.take(at, false, window, cx),
            Action::Mark | Action::Unmark => self.toggle_mark(at, cx),
            Action::Pin | Action::Unpin => self.pin(at),
            Action::Delete => self.remove(at),
        }
    }

    pub(super) fn on_panel_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, listed)) = self.panel_actions() else {
            return self.close_panel(cx);
        };
        let Some(panel) = self.panel.as_mut() else {
            return;
        };
        match panel.key(&event.keystroke, listed.len()) {
            Key::Close => self.close_panel(cx),
            Key::Run(row) => self.run(listed[row], window, cx),
            Key::Handled => {
                cx.stop_propagation();
                cx.notify();
            }
            Key::Ignored => {}
        }
    }

    /// The panel over the bottom right of the palette, and a layer behind it that closes it on
    /// a click anywhere else.
    pub(super) fn panel_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.panel.as_ref()?;
        let (at, listed) = self.panel_actions()?;
        let entry = self.entry(at)?;
        let kind: Kind = self.kinds[self.shown[at]];
        let mut rows = Vec::new();
        for (row, action) in listed.iter().copied().enumerate() {
            if action.destructive() && row > 0 {
                let rule = div()
                    .h(px(1.0))
                    .my(px(4.0))
                    .mx(px(12.0))
                    .bg(rgba(0xffffff17));
                rows.push(rule.into_any_element());
            }
            let keys = action.keys().iter().map(|label| key(label));
            let element = action_panel::row(row, action.label(), keys, panel.lit(row), &LOOK)
                .when(action.destructive(), |row| row.text_color(rgba(RED)))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered && let Some(panel) = this.panel.as_mut() {
                        panel.hover(row);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| this.run(action, window, cx)));
            rows.push(element.into_any_element());
        }
        let heading = title(&entry.content, kind).to_uppercase().into();
        let close =
            |this: &mut Palette, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Palette>| {
                this.close_panel(cx);
            };
        let layer = action_panel::layer(&LOOK, heading, panel, rows)
            .on_mouse_down(MouseButton::Left, cx.listener(close))
            .on_mouse_down(MouseButton::Right, cx.listener(close));
        Some(layer.into_any_element())
    }
}
