//! The launcher's actions panel (Ctrl+K, the footer's Actions, a right-click): what can be
//! done with the selected entry, drawn in the launcher itself rather than as a Win32 menu, so
//! it never takes the focus away. It has a search of its own; arrows choose, Enter runs, Esc
//! or a click outside closes it.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, ClipboardItem, Context, FontWeight, KeyDownEvent,
    MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px, rgba,
};

use super::palette::{Palette, now};
use super::view::{FOOTER, KEYCAP, MUTED, SOFT, keycap};
use super::{commands, launch, store};
use crate::clipboard::motion::ease_out;
use crate::clipboard::view::{DIM, FAINT, TEXT};
use model::launcher::Kind;
use model::launcher::actions::{Action, matching};
use model::menu::step;

const WIDTH: f32 = 320.0;
const ROW: f32 = 34.0;
const PAD: f32 = 6.0;
/// Darker than the launcher's glass, so the panel lifts off what it covers.
const FILL: u32 = 0x161618f7;
/// The panel rises out of the footer's Actions as it opens.
const OPEN: Duration = Duration::from_millis(160);
const RISE: f32 = 8.0;

/// The open panel: whose actions, what its search says, and which row is highlighted.
pub(super) struct Panel {
    pub(super) id: String,
    query: String,
    highlight: Option<usize>,
}

impl Palette {
    /// Open the selected row: an app through the shell, a command after the window is gone.
    pub(super) fn activate(
        &mut self,
        at: usize,
        as_admin: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(kind) = self.entry(at).map(|entry| entry.kind) else {
            return;
        };
        match kind {
            Kind::App => self.open_app(at, as_admin, cx),
            Kind::Command if !as_admin => self.run_command(at, window, cx),
            Kind::Command => {}
        }
    }

    /// A row was clicked: one click opens it.
    pub(super) fn click(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.activate(at, false, window, cx);
    }

    /// Open an app, normally or elevated, and fold without handing focus back first.
    pub(super) fn open_app(&mut self, at: usize, as_admin: bool, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(at).cloned() else {
            return;
        };
        if entry.kind != Kind::App {
            return;
        }
        store::record(&entry.id, now());
        if as_admin {
            launch::open_as_admin(&entry);
        } else {
            launch::open(&entry);
        }
        self.fold(cx, false);
    }

    pub(super) fn open_location(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(at).cloned() else {
            return;
        };
        if entry.path.is_none() {
            return;
        }
        launch::open_location(&entry);
        self.fold(cx, false);
    }

    pub(super) fn copy_path(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(at).cloned() else {
            return;
        };
        let text = entry
            .path
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or(entry.id);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    pub(super) fn toggle_favorite(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(id) = self.entry(at).map(|entry| entry.id.clone()) else {
            return;
        };
        store::toggle_favorite(&id);
        self.refilter(cx, true);
    }

    pub(super) fn move_favorite(&mut self, at: usize, delta: isize, cx: &mut Context<Self>) {
        let Some(id) = self.entry(at).map(|entry| entry.id.clone()) else {
            return;
        };
        if store::move_favorite(&id, delta) {
            self.refilter(cx, true);
        }
    }

    /// Run a breve command after the launcher window is gone, never inside its own update.
    pub(super) fn run_command(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(at).cloned() else {
            return;
        };
        if entry.kind != Kind::Command {
            return;
        }
        store::record(&entry.id, now());
        let id = entry.id;
        let previous = self.previous;
        self.close(window);
        cx.defer(move |cx| commands::run(&id, previous, cx));
    }

    /// The footer's settings button: close first, then open settings as a command.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.previous;
        self.close(window);
        cx.defer(move |cx| commands::run("breve:open settings", previous, cx));
    }

    pub(super) fn open_panel(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(id) = self.entry(at).map(|entry| entry.id.clone()) else {
            return;
        };
        self.select(at, cx);
        self.panel = Some(Panel {
            id,
            query: String::new(),
            highlight: Some(0),
        });
        cx.notify();
    }

    pub(super) fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.panel = None;
        cx.notify();
    }

    /// Whether `id` is a favorite and whether it is at either end of the favorites.
    fn favorite_state(id: &str) -> (bool, bool, bool) {
        let favorites = store::favorites();
        let position = favorites.ids().iter().position(|favorite| favorite == id);
        let last = favorites.ids().len().saturating_sub(1);
        (
            position.is_some(),
            position == Some(0),
            position == Some(last),
        )
    }

    fn actions_at(&self, at: usize, query: &str) -> Option<Vec<Action>> {
        let entry = self.entry(at)?;
        let (favorite, first, last) = Self::favorite_state(&entry.id);
        let mut actions = matching(entry, favorite, first, last, query);
        // No elevation on Linux: the launcher runs apps as the user.
        actions.retain(|action| cfg!(windows) || *action != Action::RunAsAdministrator);
        Some(actions)
    }

    /// The panel's entry, where it is in the list, and the actions its search leaves.
    fn panel_actions(&self) -> Option<(usize, Vec<Action>)> {
        let panel = self.panel.as_ref()?;
        let at = self.position(&panel.id)?;
        Some((at, self.actions_at(at, &panel.query)?))
    }

    fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some((at, _)) = self.panel_actions() else {
            return self.close_panel(cx);
        };
        self.close_panel(cx);
        match action {
            Action::OpenApplication => self.open_app(at, false, cx),
            Action::RunCommand => self.run_command(at, window, cx),
            Action::RunAsAdministrator => self.open_app(at, true, cx),
            Action::OpenFileLocation => self.open_location(at, cx),
            Action::AddFavorite | Action::RemoveFavorite => self.toggle_favorite(at, cx),
            Action::MoveUpFavorite => self.move_favorite(at, -1, cx),
            Action::MoveDownFavorite => self.move_favorite(at, 1, cx),
            Action::CopyPath => self.copy_path(at, cx),
        }
    }

    /// A shortcut shown in the panel, run without choosing its row first.
    fn panel_shortcut(&self, at: usize, key: &str, ctrl: bool, shift: bool) -> Option<Action> {
        if !ctrl {
            return None;
        }
        let available = self.actions_at(at, "")?;
        let wanted = if key == "enter" {
            Some(Action::RunAsAdministrator)
        } else if key == "f" && shift {
            if available.contains(&Action::AddFavorite) {
                Some(Action::AddFavorite)
            } else {
                Some(Action::RemoveFavorite)
            }
        } else if key == "up" && shift {
            Some(Action::MoveUpFavorite)
        } else if key == "down" && shift {
            Some(Action::MoveDownFavorite)
        } else {
            None
        }?;
        available.contains(&wanted).then_some(wanted)
    }

    pub(super) fn on_panel_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        let ctrl = key.modifiers.control;
        let shift = key.modifiers.shift;
        let command = ctrl || key.modifiers.alt || key.modifiers.platform;
        let altgr = ctrl && key.modifiers.alt && !key.modifiers.platform;
        let Some((at, listed)) = self.panel_actions() else {
            return self.close_panel(cx);
        };
        if let Some(action) = self.panel_shortcut(at, &key.key, ctrl, shift) {
            return self.run(action, window, cx);
        }
        if key.key == "enter" && ctrl {
            return;
        }
        if ctrl && shift && (key.key == "up" || key.key == "down") {
            return;
        }
        let Some(panel) = self.panel.as_mut() else {
            return;
        };
        match key.key.as_str() {
            "escape" => return self.close_panel(cx),
            "k" if ctrl => return self.close_panel(cx),
            "enter" => {
                if let Some(action) = panel.highlight.and_then(|at| listed.get(at)) {
                    return self.run(*action, window, cx);
                }
                return;
            }
            "up" | "down" => {
                let choosable = vec![true; listed.len()];
                panel.highlight = step(&choosable, panel.highlight, key.key == "down");
            }
            "backspace" => {
                panel.query.pop();
                panel.highlight = Some(0);
            }
            "space" if !command => {
                panel.query.push(' ');
                panel.highlight = Some(0);
            }
            _ => match key.key_char.as_deref() {
                Some(typed) if (!command || altgr) && !typed.chars().any(char::is_control) => {
                    panel.query.push_str(typed);
                    panel.highlight = Some(0);
                }
                _ => return,
            },
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn panel_row(
        &self,
        at: usize,
        action: Action,
        lit: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let keys = action.keys().iter().map(|label| keycap(label));
        div()
            .id(("action", at))
            .h(px(ROW))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .pl(px(12.0))
            .pr(px(7.0))
            .rounded(px(10.0))
            .when(lit, |row| row.bg(rgba(SOFT)))
            .child(div().flex_1().child(action.label()))
            .child(div().flex().gap(px(3.0)).children(keys))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered && let Some(panel) = this.panel.as_mut() {
                    panel.highlight = Some(at);
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.run(action, window, cx)))
            .into_any_element()
    }

    /// The panel over the bottom right of the launcher, and a layer behind it that closes it on
    /// a click anywhere else.
    pub(super) fn panel_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.panel.as_ref()?;
        let (at, listed) = self.panel_actions()?;
        let entry = self.entry(at)?;
        let mut rows = Vec::new();
        for (row, action) in listed.iter().enumerate() {
            rows.push(self.panel_row(row, *action, panel.highlight == Some(row), cx));
        }
        let empty = listed.is_empty().then(|| {
            div()
                .h(px(ROW))
                .flex()
                .items_center()
                .px(px(10.0))
                .text_color(rgba(DIM))
                .child("No matching actions")
        });
        let search = if panel.query.is_empty() {
            div().text_color(rgba(FAINT)).child("Search for actions")
        } else {
            div().child(format!("{}\u{258f}", panel.query))
        };
        let card = div()
            .id("panel")
            .absolute()
            .right(px(12.0))
            .bottom(px(FOOTER))
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .p(px(PAD))
            .rounded(px(18.0))
            .bg(rgba(FILL))
            .border_1()
            .border_color(rgba(0xffffff1f))
            .shadow_lg()
            .occlude()
            .text_size(px(13.0))
            .text_color(rgba(TEXT))
            .child(
                div()
                    .px(px(12.0))
                    .py(px(6.0))
                    .w(px(WIDTH - 2.0 * PAD))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgba(MUTED))
                    .line_clamp(1)
                    .text_ellipsis()
                    .child(SharedString::from(entry.name.to_uppercase())),
            )
            .child(div().flex().flex_col().children(rows).children(empty))
            .child(
                div()
                    .mt(px(6.0))
                    .h(px(34.0))
                    .flex()
                    .items_center()
                    .px(px(14.0))
                    .rounded(px(10.0))
                    .bg(rgba(KEYCAP))
                    .child(search),
            );
        let close =
            |this: &mut Palette, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Palette>| {
                this.close_panel(cx);
            };
        Some(
            div()
                .id("panel-layer")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .block_mouse_except_scroll()
                .on_mouse_down(MouseButton::Left, cx.listener(close))
                .on_mouse_down(MouseButton::Right, cx.listener(close))
                .child(
                    card.with_animation("open", Animation::new(OPEN), |card, t| {
                        let shown = ease_out(t);
                        card.bottom(px(FOOTER - RISE * (1.0 - shown)))
                            .opacity(shown)
                    }),
                )
                .into_any_element(),
        )
    }

    pub(super) fn on_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.folding {
            return;
        }
        if self.panel.is_some() {
            return self.on_panel_key(event, window, cx);
        }
        let key = &event.keystroke;
        let ctrl = key.modifiers.control;
        let shift = key.modifiers.shift;
        let command = ctrl || key.modifiers.alt || key.modifiers.platform;
        let altgr = ctrl && key.modifiers.alt && !key.modifiers.platform;
        let mut searched = true;
        match key.key.as_str() {
            "escape" => {
                self.fold(cx, true);
                return;
            }
            "enter" => return self.activate(self.selected, ctrl, window, cx),
            "k" if ctrl => {
                return match self.panel {
                    Some(_) => self.close_panel(cx),
                    None => self.open_panel(self.selected, cx),
                };
            }
            "f" if ctrl && shift => return self.toggle_favorite(self.selected, cx),
            "up" if ctrl && shift => return self.move_favorite(self.selected, -1, cx),
            "down" if ctrl && shift => return self.move_favorite(self.selected, 1, cx),
            "up" | "down" | "home" | "end" | "pageup" | "pagedown" => {
                searched = false;
                let page = 8;
                let at = if key.key == "up" {
                    self.selected.saturating_sub(1)
                } else if key.key == "down" {
                    self.selected + 1
                } else if key.key == "home" {
                    0
                } else if key.key == "pageup" {
                    self.selected.saturating_sub(page)
                } else if key.key == "pagedown" {
                    self.selected + page
                } else {
                    usize::MAX
                };
                self.select(at, cx);
            }
            "p" if ctrl => {
                searched = false;
                self.select(self.selected.saturating_sub(1), cx);
            }
            "n" if ctrl => {
                searched = false;
                self.select(self.selected + 1, cx);
            }
            "backspace" => {
                self.query.pop();
            }
            // GPUI names the space key and gives it no typed character.
            "space" if !command => self.query.push(' '),
            _ => match key.key_char.as_deref() {
                Some(typed) if (!command || altgr) && !typed.chars().any(char::is_control) => {
                    self.query.push_str(typed);
                }
                _ => return,
            },
        }
        cx.stop_propagation();
        if searched {
            self.selected = 0;
            self.refilter(cx, false);
        }
    }
}
