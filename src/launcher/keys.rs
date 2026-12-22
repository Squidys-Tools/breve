//! The launcher's keys: typing searches, the arrows and page keys choose a row, Enter opens it,
//! Ctrl+K opens its actions, Tab turns to the files. The actions panel, the alias and shortcut card and the pages have keys
//! of their own.

use gpui::{Context, KeyDownEvent, Window};

use super::palette::{Page, Palette};

impl Palette {
    pub(super) fn on_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.folding {
            return;
        }
        match self.page {
            Page::List => {}
            Page::Emoji(_) => return self.on_emoji_key(event, window, cx),
            Page::History(_) => return self.on_history_key(event, window, cx),
            Page::Snippets(_) => return self.on_snippets_key(event, window, cx),
            Page::Files(_) => return self.on_files_key(event, window, cx),
        }
        if self.assign.is_some() {
            return self.on_assign_key(event, cx);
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
            "enter" if self.is_answer(self.selected) => return self.answer_key(ctrl, shift, cx),
            "enter" => return self.activate(self.selected, ctrl, window, cx),
            "a" if ctrl && shift => return self.assign_alias(self.selected, cx),
            "k" if ctrl && shift => return self.assign_shortcut(self.selected, cx),
            "k" if ctrl => {
                return match self.panel {
                    Some(_) => self.close_panel(cx),
                    None => self.open_panel(self.selected, cx),
                };
            }
            "tab" if self.can_show_files() => return self.preview_file(self.selected, cx),
            "o" if ctrl && !altgr => return self.open_location(self.selected, cx),
            "c" if ctrl && shift => return self.copy_path(self.selected, cx),
            "c" if ctrl && !altgr => return self.copy_file(self.selected, cx),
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
