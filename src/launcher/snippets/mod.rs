//! The launcher's snippet pages, after Raycast's: a search over the snippets with the selected
//! one's text beside it, the form that makes or changes one (`edit`), and the questions a snippet
//! with arguments asks (`ask`). Enter puts the snippet into the app that was in front on Windows,
//! and copies it on Linux. The library and what is typed elsewhere are `crate::snippets`.

mod ask;
mod edit;
mod field;
pub(super) mod view;

use gpui::{ClipboardItem, ClipboardKind, Context, KeyDownEvent, ScrollHandle, Window};

use super::palette::{Page, Palette};
use crate::log::LogErr;
use crate::os;
use crate::snippets;
use ask::Ask;
use edit::Editor;
use model::snippets::Id;

/// The launcher's rows that open the search and the form.
pub(super) const ID: &str = "breve:snippets";
pub(super) const NEW: &str = "breve:new-snippet";

/// The snippet pages' state, while the launcher shows them.
pub(super) struct Drawer {
    query: String,
    selected: usize,
    scroll: ScrollHandle,
    /// What was just done, in the footer until the next key.
    note: Option<String>,
    /// Delete was asked for this one once; asked again, it goes.
    doomed: Option<Id>,
    over: Over,
}

/// What is over the search.
enum Over {
    Nothing,
    Edit(Box<Editor>),
    Ask(Box<Ask>),
}

impl Drawer {
    fn new(over: Over) -> Drawer {
        Drawer {
            query: String::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            note: None,
            doomed: None,
            over,
        }
    }

    fn found(&self) -> Vec<Id> {
        let library = snippets::library();
        let found = library.matching(&self.query);
        found.into_iter().map(|(id, _)| id).collect()
    }

    fn chosen(&self) -> Option<Id> {
        self.found().get(self.selected).copied()
    }

    /// Select `id` where the search lists it, clearing the search if it doesn't.
    fn select(&mut self, id: Id) {
        if !self.found().contains(&id) {
            self.query.clear();
        }
        self.selected = (self.found().iter()).position(|at| *at == id).unwrap_or(0);
        self.scroll.scroll_to_item(self.selected);
    }
}

impl Palette {
    fn drawer(&self) -> Option<&Drawer> {
        match &self.page {
            Page::Snippets(drawer) => Some(drawer),
            Page::List | Page::Emoji(_) | Page::History(_) | Page::Files(_) => None,
        }
    }

    fn drawer_mut(&mut self) -> Option<&mut Drawer> {
        match &mut self.page {
            Page::Snippets(drawer) => Some(drawer),
            Page::List | Page::Emoji(_) | Page::History(_) | Page::Files(_) => None,
        }
    }

    fn show_drawer(&mut self, drawer: Drawer, cx: &mut Context<Self>) {
        self.panel = None;
        self.page = Page::Snippets(Box::new(drawer));
        cx.notify();
    }

    /// Turn to the search, with `note` in its footer.
    pub(super) fn show_snippets(&mut self, note: Option<String>, cx: &mut Context<Self>) {
        let drawer = Drawer {
            note,
            ..Drawer::new(Over::Nothing)
        };
        self.show_drawer(drawer, cx);
    }

    /// Turn to the form for a new snippet, or for the one left unfinished.
    pub(super) fn new_snippet(&mut self, cx: &mut Context<Self>) {
        let editor = Editor::unfinished().unwrap_or_else(|| Editor::new(None));
        self.show_drawer(Drawer::new(Over::Edit(Box::new(editor))), cx);
    }

    /// Back to the search from what is over it, on the snippet `id`.
    fn close_over(&mut self, id: Option<Id>, note: Option<String>, cx: &mut Context<Self>) {
        if let Some(drawer) = self.drawer_mut() {
            drawer.over = Over::Nothing;
            drawer.note = note;
            if let Some(id) = id {
                drawer.select(id);
            }
        }
        cx.notify();
    }

    fn edit_snippet(&mut self, cx: &mut Context<Self>) {
        if let Some(drawer) = self.drawer_mut()
            && let Some(id) = drawer.chosen()
        {
            drawer.over = Over::Edit(Box::new(Editor::new(Some(id))));
            cx.notify();
        }
    }

    fn duplicate_snippet(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.drawer().and_then(Drawer::chosen) else {
            return;
        };
        if let Some(copy) = snippets::duplicate(id) {
            self.close_over(
                Some(copy),
                Some("Duplicated, without its keyword".into()),
                cx,
            );
        }
    }

    /// The first time asks for a second: a snippet was written by hand and there is no undo.
    fn delete_snippet(&mut self, cx: &mut Context<Self>) {
        let Some(drawer) = self.drawer_mut() else {
            return;
        };
        let Some(id) = drawer.chosen() else {
            return;
        };
        if drawer.doomed.replace(id) == Some(id) {
            snippets::remove(id);
            drawer.doomed = None;
            drawer.note = Some("Deleted".into());
            drawer.selected = drawer.selected.min(drawer.found().len().saturating_sub(1));
        }
        cx.notify();
    }

    /// The selected snippet was chosen: ask for what it needs, or put it where the launcher came
    /// from, or `copy` it.
    fn choose_snippet(&mut self, copy: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.drawer().and_then(Drawer::chosen) else {
            return;
        };
        let text = snippets::library().get(id).map(|kept| kept.text.clone());
        let Some(text) = text else {
            return;
        };
        if snippets::arguments(&text).is_empty() {
            self.put_snippet(text, Vec::new(), None, copy, window, cx);
        } else {
            self.ask(id, None, copy, cx);
        }
    }

    /// Fill `text` and put it into the app the launcher came from, or on the clipboard.
    fn put_snippet(
        &mut self,
        text: String,
        given: Vec<(String, String)>,
        after: Option<char>,
        copy: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !copy && os::typing::reaches() {
            let previous = self.previous;
            self.close(window);
            return snippets::put(text, given, after, previous);
        }
        let filled = cx
            .background_executor()
            .spawn(async move { snippets::ready(&text, &given, after).0 });
        cx.spawn(async move |this, cx| {
            let text = filled.await;
            this.update(cx, |this, cx| {
                cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text));
                this.fold(cx, true);
            })
            .log_err();
        })
        .detach();
    }

    pub(super) fn on_snippets_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drawer) = self.drawer_mut() else {
            return;
        };
        match drawer.over {
            Over::Nothing => {}
            Over::Edit(_) => return self.on_edit_key(event, cx),
            Over::Ask(_) => return self.on_ask_key(event, window, cx),
        }
        let key = &event.keystroke;
        let (ctrl, alt) = (key.modifiers.control, key.modifiers.alt);
        let command = ctrl || alt || key.modifiers.platform;
        let altgr = ctrl && alt && !key.modifiers.platform;
        cx.stop_propagation();
        drawer.note = None;
        if !(key.key == "backspace" && ctrl) {
            drawer.doomed = None;
        }
        let last = drawer.found().len().saturating_sub(1);
        let mut searched = true;
        match key.key.as_str() {
            "escape" if !drawer.query.is_empty() => drawer.query.clear(),
            "escape" => return self.leave_page(cx),
            "enter" => return self.choose_snippet(ctrl, window, cx),
            "n" if ctrl && !alt => return self.new_snippet(cx),
            "e" if ctrl && !alt => return self.edit_snippet(cx),
            "d" if ctrl && !alt => return self.duplicate_snippet(cx),
            "backspace" if ctrl => return self.delete_snippet(cx),
            "up" | "down" | "home" | "end" => {
                searched = false;
                drawer.selected = match key.key.as_str() {
                    "up" => drawer.selected.saturating_sub(1),
                    "down" => (drawer.selected + 1).min(last),
                    "home" => 0,
                    _ => last,
                };
            }
            "backspace" => {
                drawer.query.pop();
            }
            // GPUI names the space key and gives it no typed character.
            "space" if !command => drawer.query.push(' '),
            _ => match key.key_char.as_deref() {
                Some(typed) if (!command || altgr) && !typed.chars().any(char::is_control) => {
                    drawer.query.push_str(typed);
                }
                _ => return cx.notify(),
            },
        }
        if searched {
            drawer.selected = 0;
        }
        drawer.scroll.scroll_to_item(drawer.selected);
        cx.notify();
    }
}
