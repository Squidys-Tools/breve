//! What the launcher's rows do, and its actions panel (`crate::action_panel`).

use gpui::{
    AnyElement, ClipboardItem, ClipboardKind, Context, KeyDownEvent, MouseButton, MouseDownEvent,
    SharedString, Window, prelude::*,
};

use super::palette::{Palette, now};
use super::view::{FOOTER, KEYCAP, MUTED, SOFT, keycap};
use super::{commands, emoji, files, history, shortcuts, snippets, store};
use crate::action_panel::{self, Key, Look};
use crate::os;
use model::launcher::actions::{Action, Facts, Shortcut, calculator, matching};
use model::launcher::{Kind, Launch};

pub(super) const LOOK: Look = Look {
    width: 320.0,
    footer: FOOTER,
    radius: 18.0,
    rows: 10,
    pills: false,
    lit: SOFT,
    title: MUTED,
    field: KEYCAP,
};

pub(super) type Panel = action_panel::Panel<String>;

impl Palette {
    /// Open the selected row: an app through the shell, a command after the window is gone, a
    /// page in place of the list.
    pub(super) fn activate(
        &mut self,
        at: usize,
        as_admin: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_answer(at) {
            return self.run_answer(Action::CopyAnswer, cx);
        }
        let Some(entry) = self.entry(at) else {
            return;
        };
        match entry.kind {
            Kind::App if as_admin && os::launch::CAN_ELEVATE => {
                self.open_app(at, Launch::Elevated, cx);
            }
            Kind::App => self.open_app(at, Launch::Normal, cx),
            Kind::File if as_admin => self.open_location(at, cx),
            Kind::File => self.open_file(at, cx),
            Kind::Command if !as_admin => self.run_command(at, window, cx),
            Kind::Page if !as_admin => self.open_page(at, cx),
            Kind::Command | Kind::Page => {}
        }
    }

    /// Turn to the page the row names.
    fn open_page(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(id) = self.entry(at).map(|entry| entry.id.clone()) else {
            return;
        };
        store::record(&id, now());
        match id.as_str() {
            emoji::ID => self.show_emoji(true, cx),
            history::ID => self.show_history(cx),
            snippets::ID => self.show_snippets(None, cx),
            snippets::NEW => self.new_snippet(cx),
            files::ID => self.show_files(String::new(), None, cx),
            _ => eprintln!("breve: the launcher has no page {id}"),
        }
    }

    /// A row was clicked: one click opens it.
    pub(super) fn click(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.activate(at, false, window, cx);
    }

    /// Open an app, normally or elevated, and fold without handing focus back first.
    pub(super) fn open_app(&mut self, at: usize, how: Launch, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(at).cloned() else {
            return;
        };
        if entry.kind != Kind::App {
            return;
        }
        store::record(&entry.id, now());
        os::launch::open(&entry, how);
        self.fold(cx, false);
    }

    pub(super) fn open_location(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(at).cloned() else {
            return;
        };
        if entry.path.is_none() {
            return;
        }
        os::launch::open_location(&entry);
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
        cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text));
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

    /// The footer's settings button.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_words("breve:open settings", window, cx);
    }

    /// Close first, then run the command with this id.
    pub(super) fn run_words(
        &mut self,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous = self.previous;
        self.close(window);
        cx.defer(move |cx| commands::run(id, previous, cx));
    }

    pub(super) fn open_panel(&mut self, at: usize, cx: &mut Context<Self>) {
        let id = match self.is_answer(at) {
            true => Some(model::calc::ID.to_string()),
            false => self.entry(at).map(|entry| entry.id.clone()),
        };
        let Some(id) = id else {
            return;
        };
        self.select(at, cx);
        self.assign = None;
        self.panel = Some(Panel::new(id));
        cx.notify();
    }

    pub(super) fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.panel = None;
        cx.notify();
    }

    fn facts(&self, id: &str) -> Facts {
        let favorites = store::favorites();
        let position = favorites.ids().iter().position(|favorite| favorite == id);
        let last = favorites.ids().len().saturating_sub(1);
        Facts {
            is_previewed: self.finder().is_some(),
            favorite: position.is_some(),
            first_favorite: position == Some(0),
            last_favorite: position == Some(last),
            can_elevate: os::launch::CAN_ELEVATE,
            has_alias: self.bindings.alias(id).is_some(),
            shortcut: match shortcuts::own(id) {
                _ if !Self::can_have_shortcut(id) => Shortcut::Unavailable,
                Some(_) => Shortcut::Own,
                None if self.shortcuts.contains_key(id) => Shortcut::Given,
                None => Shortcut::None,
            },
        }
    }

    /// Whether the entry can be given a shortcut: not where the desktop gives apps none, nor where
    /// it keeps the keys of one breve asked for already.
    pub(super) fn can_have_shortcut(id: &str) -> bool {
        os::hotkey::offered() && (cfg!(windows) || shortcuts::own(id).is_none())
    }

    /// Whether another app has the keys of the entry's shortcut.
    pub(super) fn shortcut_refused(id: &str) -> bool {
        match shortcuts::own(id) {
            Some(shortcut) => shortcut.taken(),
            None => shortcuts::refused(id),
        }
    }

    fn actions_at(&self, at: usize, query: &str) -> Option<Vec<Action>> {
        if self.is_answer(at) {
            return Some(calculator(self.swappable(), query));
        }
        let entry = self.entry(at)?;
        Some(matching(entry, self.facts(&entry.id), query))
    }

    /// The panel's entry, where it is in the list, and the actions its search leaves.
    fn panel_actions(&self) -> Option<(usize, Vec<Action>)> {
        let panel = self.panel.as_ref()?;
        let at = self.position(&panel.id)?;
        Some((at, self.actions_at(at, panel.query())?))
    }

    fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some((at, _)) = self.panel_actions() else {
            return self.close_panel(cx);
        };
        self.close_panel(cx);
        match action {
            Action::OpenApplication => self.open_app(at, Launch::Normal, cx),
            Action::Quick(quick) => self.open_app(at, Launch::Quick(quick), cx),
            Action::RunCommand => self.run_command(at, window, cx),
            Action::OpenPage => self.open_page(at, cx),
            Action::RunAsAdministrator => self.open_app(at, Launch::Elevated, cx),
            Action::OpenFileLocation => self.open_location(at, cx),
            Action::OpenFile => self.open_file(at, cx),
            Action::PreviewFile => self.preview_file(at, cx),
            Action::LeaveFolderOut => self.leave_folder_out(at, cx),
            Action::CopyFile => self.copy_file(at, cx),
            Action::AddFavorite | Action::RemoveFavorite => self.toggle_favorite(at, cx),
            Action::MoveUpFavorite => self.move_favorite(at, -1, cx),
            Action::MoveDownFavorite => self.move_favorite(at, 1, cx),
            Action::SetAlias => self.assign_alias(at, cx),
            Action::RemoveAlias => self.remove_alias(at, cx),
            Action::SetShortcut => self.assign_shortcut(at, cx),
            Action::RemoveShortcut => self.remove_shortcut(at, cx),
            Action::CopyPath => self.copy_path(at, cx),
            Action::CopyAnswer
            | Action::CopyQuestion
            | Action::PutAnswerInSearch
            | Action::SwapUnits
            | Action::ShowHistory => self.run_answer(action, cx),
        }
    }

    /// A shortcut shown in the panel, run without choosing its row first.
    fn panel_shortcut(&self, at: usize, key: &str, ctrl: bool, shift: bool) -> Option<Action> {
        if !ctrl {
            return None;
        }
        let available = self.actions_at(at, "")?;
        let wanted = if key == "enter" && self.is_answer(at) {
            Some(match shift {
                true => Action::SwapUnits,
                false => Action::PutAnswerInSearch,
            })
        } else if key == "enter" {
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
        } else if key == "a" && shift {
            Some(Action::SetAlias)
        } else if key == "k" && shift {
            Some(Action::SetShortcut)
        } else if key == "o" {
            Some(Action::OpenFileLocation)
        } else if key == "c" && shift {
            Some(Action::CopyPath)
        } else if key == "c" {
            Some(Action::CopyFile)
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
        match panel.key(key, listed.len()) {
            Key::Close => self.close_panel(cx),
            Key::Run(row) => self.run(listed[row], window, cx),
            Key::Handled => {
                cx.stop_propagation();
                cx.notify();
            }
            Key::Ignored => {}
        }
    }

    /// The panel over the bottom right of the launcher, and a layer behind it that closes it on
    /// a click anywhere else.
    pub(super) fn panel_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.panel.as_ref()?;
        let (at, listed) = self.panel_actions()?;
        let (title, quick) = match self.is_answer(at) {
            true => ("CALCULATOR".to_string(), &[][..]),
            false => {
                let entry = self.entry(at)?;
                (entry.name.to_uppercase(), &entry.quick[..])
            }
        };
        let mut rows = Vec::new();
        for (row, action) in listed.iter().copied().enumerate() {
            let label = SharedString::from(action.label(quick).to_owned());
            let keys = action.keys().iter().map(|label| keycap(*label));
            let element = action_panel::row(row, label, keys, panel.lit(row), &LOOK)
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered && let Some(panel) = this.panel.as_mut() {
                        panel.hover(row);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| this.run(action, window, cx)));
            rows.push(element.into_any_element());
        }
        let close =
            |this: &mut Palette, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Palette>| {
                this.close_panel(cx);
            };
        let layer = action_panel::layer(&LOOK, title.into(), panel, rows)
            .on_mouse_down(MouseButton::Left, cx.listener(close))
            .on_mouse_down(MouseButton::Right, cx.listener(close));
        Some(layer.into_any_element())
    }
}
