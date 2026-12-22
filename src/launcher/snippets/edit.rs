//! The form that makes a snippet or changes one: its name, its text, with the placeholders a
//! click puts in it, and its keyword. Left without saving (the launcher closes when a click goes
//! elsewhere), what was typed is kept for the next time the form opens.

use std::sync::Mutex;

use gpui::{
    AnyElement, Context, Div, FontWeight, KeyDownEvent, SharedString, div, prelude::*, px, rgba,
};

use super::super::palette::Palette;
use super::super::view::{KEYCAP, LIST, MUTED, SOFT};
use super::field::{Field, Typed, mouse};
use super::view::{action, divider, footer, heading, pill};
use super::{Drawer, Over};
use crate::clipboard::view::{DIM, TEXT};
use crate::snippets;
use model::snippets::placeholder::OFFERED;
use model::snippets::{Id, Problem, Snippet};

/// What was typed and not saved.
static UNFINISHED: Mutex<Option<(Option<Id>, Snippet)>> = Mutex::new(None);

fn unfinished() -> std::sync::MutexGuard<'static, Option<(Option<Id>, Snippet)>> {
    UNFINISHED.lock().unwrap_or_else(|err| err.into_inner())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Name,
    Text,
    Keyword,
}

impl Part {
    const ALL: [Part; 3] = [Part::Name, Part::Text, Part::Keyword];
}

pub(super) struct Editor {
    /// The snippet being changed; None for a new one.
    id: Option<Id>,
    /// As it was when the form opened.
    before: Snippet,
    name: Field,
    text: Field,
    keyword: Field,
    focus: Part,
    problem: Option<Problem>,
    /// Esc was pressed with changes in the form: once more leaves without them.
    leaving: bool,
}

impl Editor {
    pub(super) fn new(id: Option<Id>) -> Editor {
        // One left unfinished on the same snippet goes on where it was.
        let left = unfinished().clone().filter(|(at, _)| *at == id);
        let kept = id.and_then(|id| snippets::library().get(id).cloned());
        let before = kept.unwrap_or_default();
        let snippet = left.map_or_else(|| before.clone(), |(_, snippet)| snippet);
        let keyword = snippet.keyword.as_deref().unwrap_or_default();
        Editor {
            id,
            before,
            name: Field::line(&snippet.name, "What to find it by"),
            text: Field::lines(&snippet.text, "The text it stands for"),
            keyword: Field::line(keyword, "Optional, such as ;sig"),
            focus: Part::Name,
            problem: None,
            leaving: false,
        }
    }

    /// The form as it was left, if it was.
    pub(super) fn unfinished() -> Option<Editor> {
        let (id, _) = unfinished().clone()?;
        // The snippet it was changing may be gone since.
        let known = id.is_none_or(|id| snippets::library().get(id).is_some());
        known.then(|| Editor::new(id))
    }

    fn snippet(&self) -> Snippet {
        let keyword = self.keyword.text.text().trim();
        Snippet {
            name: self.name.text.text().trim().to_owned(),
            text: self.text.text.text().to_owned(),
            keyword: (!keyword.is_empty()).then(|| keyword.to_owned()),
        }
    }

    fn field(&mut self, part: Part) -> &mut Field {
        match part {
            Part::Name => &mut self.name,
            Part::Text => &mut self.text,
            Part::Keyword => &mut self.keyword,
        }
    }

    /// Something was typed: keep it, and look again at what was wrong, but only that.
    fn changed(&mut self) {
        let snippet = self.snippet();
        *unfinished() = (snippet != self.before).then_some((self.id, snippet.clone()));
        self.leaving = false;
        if self.problem.is_some() || self.focus == Part::Keyword {
            self.problem = snippets::library()
                .problem(&snippet, self.id)
                .filter(|problem| match problem {
                    Problem::NoName | Problem::NoText => self.problem.is_some(),
                    Problem::BadKeyword | Problem::KeywordTaken(_) => true,
                });
        }
    }

    fn step(&mut self, back: bool) {
        let at = Part::ALL.iter().position(|part| *part == self.focus);
        let count = Part::ALL.len();
        let by = if back { count - 1 } else { 1 };
        self.focus = Part::ALL[(at.unwrap_or(0) + by) % count];
    }
}

impl Drawer {
    fn editor(&mut self) -> Option<&mut Editor> {
        match &mut self.over {
            Over::Edit(editor) => Some(editor),
            Over::Nothing | Over::Ask(_) => None,
        }
    }
}

impl Palette {
    fn editor(&mut self) -> Option<&mut Editor> {
        self.drawer_mut()?.editor()
    }

    pub(super) fn on_edit_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let key = &event.keystroke;
        let ctrl = key.modifiers.control;
        let Some(editor) = self.editor() else {
            return;
        };
        match key.key.as_str() {
            "escape" => return self.leave_editor(cx),
            "enter" if ctrl => return self.save_snippet(cx),
            "s" if ctrl && !key.modifiers.alt => return self.save_snippet(cx),
            "tab" => editor.step(key.modifiers.shift),
            "enter" if editor.focus != Part::Text => editor.step(false),
            _ => {
                let part = editor.focus;
                if editor.field(part).key(key, cx) == Typed::Taken {
                    editor.changed();
                }
            }
        }
        cx.notify();
    }

    fn save_snippet(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.editor() else {
            return;
        };
        match snippets::save(editor.snippet(), editor.id) {
            Ok(id) => {
                *unfinished() = None;
                self.close_over(Some(id), Some("Saved".into()), cx);
            }
            Err(problem) => {
                editor.focus = match problem {
                    Problem::NoName => Part::Name,
                    Problem::NoText => Part::Text,
                    Problem::BadKeyword | Problem::KeywordTaken(_) => Part::Keyword,
                };
                editor.problem = Some(problem);
                cx.notify();
            }
        }
    }

    /// Back to the search; with changes in the form, only when asked twice.
    fn leave_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.editor() else {
            return;
        };
        if editor.snippet() != editor.before && !editor.leaving {
            editor.leaving = true;
            return cx.notify();
        }
        let id = editor.id;
        *unfinished() = None;
        self.close_over(id, None, cx);
    }

    pub(super) fn edit_page(&mut self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let Some(editor) = self.editor() else {
            return [div().into_any_element(), div().into_any_element()];
        };
        let title = match editor.id {
            Some(_) => "Edit Snippet",
            None => "New Snippet",
        };
        let said = match (&editor.problem, editor.leaving) {
            (_, true) => Some("Esc again leaves without your changes".to_owned()),
            (Some(problem), false) => Some(problem.message()),
            (None, false) => None,
        };
        let focus = editor.focus;
        let name = editor.name.draw("snippet-name", focus == Part::Name);
        let text = editor.text.draw("snippet-text", focus == Part::Text);
        let keyword = editor
            .keyword
            .draw("snippet-keyword", focus == Part::Keyword);
        let field = |drawn, part: Part, cx: &mut Context<Palette>| {
            mouse(drawn, cx, move |this, press| {
                let editor = this.editor()?;
                if press {
                    editor.focus = part;
                }
                (editor.focus == part).then(|| editor.field(part))
            })
        };
        let offered = OFFERED.map(|(label, tag)| {
            div()
                .id(label)
                .px(px(9.0))
                .py(px(3.0))
                .rounded_full()
                .bg(rgba(SOFT))
                .hover(|tag| tag.bg(rgba(KEYCAP)))
                .text_size(px(12.0))
                .text_color(rgba(DIM))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = this.editor() {
                        editor.focus = Part::Text;
                        editor.text.insert(tag);
                        editor.changed();
                        cx.notify();
                    }
                }))
        });
        let form = div()
            .h(px(LIST))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .px(px(16.0))
            .pt(px(12.0))
            .child(labelled("Name", 34.0, field(name, Part::Name, cx)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(12.0))
                    .child(label("Snippet"))
                    .child(field(text, Part::Text, cx).h_full()),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .pl(px(LABEL + 12.0))
                    .children(offered),
            )
            .child(labelled("Keyword", 34.0, field(keyword, Part::Keyword, cx)));
        let save = action("snippet-save", "Save Snippet", &["Ctrl", "\u{21b5}"], true)
            .font_weight(FontWeight::SEMIBOLD)
            .on_click(cx.listener(|this, _, _, cx| this.save_snippet(cx)));
        let cancel = action("snippet-cancel", "Cancel", &["Esc"], true)
            .on_click(cx.listener(|this, _, _, cx| this.leave_editor(cx)));
        let body = div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(form)
            .child(footer(
                said,
                pill().child(save).child(divider()).child(cancel),
            ))
            .into_any_element();
        let back = cx.listener(|this: &mut Palette, _: &gpui::ClickEvent, _, cx| {
            this.leave_editor(cx);
        });
        [heading(title, back).into_any_element(), body]
    }
}

const LABEL: f32 = 64.0;

pub(super) fn label(text: impl Into<SharedString>) -> Div {
    div()
        .w(px(LABEL))
        .flex_none()
        .pt(px(7.0))
        .text_right()
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(rgba(MUTED))
        .child(text.into())
}

/// A line of the form, `height` tall: its label and its field.
pub(super) fn labelled(text: impl Into<SharedString>, height: f32, field: impl IntoElement) -> Div {
    div()
        .h(px(height))
        .flex_none()
        .flex()
        .gap(px(12.0))
        .text_color(rgba(TEXT))
        .child(label(text))
        .child(field)
}
