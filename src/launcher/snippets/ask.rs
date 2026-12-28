//! What a snippet with arguments asks for before it is put in: a field for each, or its options to
//! step through where it lists some. It opens over the search when one is chosen there, and by
//! itself when a keyword is typed in an app, which gets the snippet back.

use gpui::{
    AnyElement, Context, FontWeight, KeyDownEvent, SharedString, Window, div, prelude::*, px, rgba,
};

use super::super::palette::Palette;
use super::super::view::{KEYCAP, LIST, MUTED, SOFT};
use super::edit::labelled;
use super::field::{Field, Typed, mouse};
use super::view::{action, divider, footer, heading, pill, put_label};
use super::{Drawer, Over};
use crate::clipboard::view::{DIM, TEXT};
use crate::sheen;
use crate::snippets;
use model::snippets::Id;
use model::snippets::placeholder::Argument;

/// An argument's answer so far.
enum Answer {
    Text(Field),
    /// The option at this place in the argument's.
    Choice(usize),
}

pub(super) struct Ask {
    id: Id,
    name: String,
    text: String,
    asked: Vec<(Argument, Answer)>,
    focus: usize,
    /// The delimiter its keyword was typed with; None too when it was chosen in the search.
    after: Option<char>,
    copy: bool,
    /// Its keyword was typed in an app, so leaving goes back there.
    typed: bool,
}

impl Palette {
    /// Ask for what the snippet `id` needs. From the search it goes over it; otherwise its keyword
    /// was typed in an app, with `after` behind it.
    pub(in crate::launcher) fn ask(
        &mut self,
        id: Id,
        after: Option<char>,
        copy: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(snippet) = snippets::library().get(id).cloned() else {
            return;
        };
        let typed = self.drawer().is_none();
        let asked = (snippets::arguments(&snippet.text).into_iter())
            .map(|argument| {
                let chosen = argument.default.as_ref();
                let answer = match argument.options.is_empty() {
                    true => Answer::Text(Field::line(
                        "",
                        chosen.cloned().unwrap_or_else(|| "Type it here".into()),
                    )),
                    false => Answer::Choice(
                        (argument.options.iter())
                            .position(|option| Some(option) == chosen)
                            .unwrap_or(0),
                    ),
                };
                (argument, answer)
            })
            .collect();
        let over = Over::Ask(Box::new(Ask {
            id,
            name: snippet.name,
            text: snippet.text,
            asked,
            focus: 0,
            after,
            copy,
            typed,
        }));
        match self.drawer_mut() {
            Some(drawer) => drawer.over = over,
            None => self.show_drawer(Drawer::new(over), cx),
        }
        cx.notify();
    }

    fn asking(&mut self) -> Option<&mut Ask> {
        match &mut self.drawer_mut()?.over {
            Over::Ask(ask) => Some(ask),
            Over::Nothing | Over::Edit(_) => None,
        }
    }

    pub(super) fn on_ask_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let key = &event.keystroke;
        let Some(ask) = self.asking() else {
            return;
        };
        let count = ask.asked.len();
        let focused = ask.asked.get_mut(ask.focus);
        match key.key.as_str() {
            "escape" => return self.leave_ask(cx),
            // Enter goes on to the next one, and puts the snippet in from the last.
            "enter" if key.modifiers.control || ask.focus + 1 >= count => {
                return self.answer_ask(window, cx);
            }
            "enter" | "down" => ask.focus = (ask.focus + 1).min(count.saturating_sub(1)),
            "up" => ask.focus = ask.focus.saturating_sub(1),
            "tab" if key.modifiers.shift => ask.focus = (ask.focus + count - 1) % count.max(1),
            "tab" => ask.focus = (ask.focus + 1) % count.max(1),
            _ => match focused {
                Some((_, Answer::Text(field))) => {
                    if field.key(key, cx) == Typed::Ignored {
                        return;
                    }
                }
                Some((argument, Answer::Choice(at))) => {
                    let options = argument.options.len();
                    match key.key.as_str() {
                        "left" => *at = (*at + options - 1) % options,
                        "right" | "space" => *at = (*at + 1) % options,
                        _ => return,
                    }
                }
                None => return,
            },
        }
        cx.notify();
    }

    fn answer_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ask) = self.asking() else {
            return;
        };
        let given = (ask.asked.iter())
            .map(|(argument, answer)| {
                let value = match answer {
                    Answer::Text(field) => field.text.text().to_owned(),
                    Answer::Choice(at) => argument.options.get(*at).cloned().unwrap_or_default(),
                };
                (argument.name.clone(), value)
            })
            .collect();
        let (text, after, copy) = (ask.text.clone(), ask.after, ask.copy);
        self.put_snippet(text, given, after, copy, window, cx);
    }

    fn leave_ask(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.asking() else {
            return;
        };
        if ask.typed {
            self.fold(cx, true);
        } else {
            let id = ask.id;
            self.close_over(Some(id), None, cx);
        }
    }

    pub(super) fn ask_page(&mut self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let Some(ask) = self.asking() else {
            return [div().into_any_element(), div().into_any_element()];
        };
        let title = ask.name.clone();
        let copy = ask.copy;
        let mut rows = Vec::new();
        for (at, (argument, answer)) in ask.asked.iter().enumerate() {
            let focused = at == ask.focus;
            let answer = match answer {
                Answer::Text(field) => {
                    let drawn = field.draw(("snippet-argument", at), focused);
                    mouse(drawn, cx, move |this, press| {
                        let ask = this.asking()?;
                        if press {
                            ask.focus = at;
                        }
                        let on = ask.focus == at;
                        match ask.asked.get_mut(at) {
                            Some((_, Answer::Text(field))) if on => Some(field),
                            Some(_) | None => None,
                        }
                    })
                    .into_any_element()
                }
                Answer::Choice(chosen) => {
                    choices(at, &argument.options, *chosen, focused, cx).into_any_element()
                }
            };
            rows.push(labelled(argument.name.clone(), 34.0, answer));
        }
        let form = div()
            .id("snippet-arguments")
            .h(px(LIST))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .px(px(16.0))
            .pt(px(12.0))
            .overflow_y_scroll()
            .children(rows);
        let put = action("snippet-put", put_label(copy), &["\u{21b5}"], true)
            .font_weight(FontWeight::SEMIBOLD)
            .on_click(cx.listener(|this, _, window, cx| this.answer_ask(window, cx)));
        let cancel = action("snippet-leave", "Cancel", &["Esc"], true)
            .on_click(cx.listener(|this, _, _, cx| this.leave_ask(cx)));
        let body = div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(form)
            .child(footer(
                None,
                pill().child(put).child(divider()).child(cancel),
            ))
            .into_any_element();
        let back = cx.listener(|this: &mut Palette, _: &gpui::ClickEvent, _, cx| {
            this.leave_ask(cx);
        });
        [heading(title, back).into_any_element(), body]
    }
}

fn choices(
    argument: usize,
    options: &[String],
    chosen: usize,
    focused: bool,
    cx: &mut Context<Palette>,
) -> gpui::Div {
    let options = options.iter().enumerate().map(|(at, option)| {
        let on = at == chosen;
        div()
            .id((SharedString::from(format!("option-{argument}")), at))
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(sheen::ROW_RADIUS))
            .border_1()
            .border_color(rgba(if on && focused { MUTED } else { 0 }))
            .bg(rgba(if on { KEYCAP } else { SOFT }))
            .text_size(px(13.0))
            .text_color(rgba(if on { TEXT } else { DIM }))
            .child(SharedString::from(option.clone()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(ask) = this.asking() {
                    ask.focus = argument;
                    if let Some((_, Answer::Choice(chosen))) = ask.asked.get_mut(argument) {
                        *chosen = at;
                    }
                    cx.notify();
                }
            }))
    });
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .children(options.collect::<Vec<_>>())
}
