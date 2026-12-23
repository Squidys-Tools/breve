//! A text field of the snippet pages, drawn and typed into: `model::text_field` holds the text
//! and the caret, this knows where they are on screen, so a click, a drag, Up and Down find their
//! place in wrapped text and the caret stays in view.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    Bounds, ClipboardItem, ClipboardKind, Context, Div, ElementId, HighlightStyle, Keystroke,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollHandle, SharedString,
    StyledText, TextLayout, canvas, combine_highlights, div, fill, point, prelude::*, px, rgba,
    size,
};

use super::super::palette::Palette;
use super::super::view::{KEYCAP, MUTED, SOFT};
use crate::clipboard::view::TEXT;
use model::snippets::placeholder::spans;
use model::text_field::TextField;

const SELECTED: u32 = 0x3b82f680;
pub(super) const PLACEHOLDER: u32 = 0x8ab4ffff;
const RING: u32 = 0xffffff47;
const CARET: f32 = 1.5;
/// Holds an empty field's line open: GPUI lays out nothing for no text.
const EMPTY: &str = "\u{200b}";

/// What a key did to a field.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Typed {
    Taken,
    /// Not a field's key.
    Ignored,
}

pub(super) struct Field {
    pub(super) text: TextField,
    /// Many lines, which wrap, with their placeholders coloured.
    lines: bool,
    hint: SharedString,
    scroll: ScrollHandle,
    /// Where the text is, once it has been painted.
    painted: Rc<RefCell<Option<TextLayout>>>,
    /// Bring the caret into view at the next paint.
    follow: Rc<Cell<bool>>,
    /// Where Up and Down aim, while they are pressed in a row.
    aim: Option<Pixels>,
}

impl Field {
    pub(super) fn line(text: &str, hint: impl Into<SharedString>) -> Field {
        Field {
            text: TextField::line(text),
            lines: false,
            hint: hint.into(),
            scroll: ScrollHandle::new(),
            painted: Rc::default(),
            follow: Rc::new(Cell::new(true)),
            aim: None,
        }
    }

    pub(super) fn lines(text: &str, hint: impl Into<SharedString>) -> Field {
        Field {
            text: TextField::lines(text),
            lines: true,
            ..Field::line("", hint)
        }
    }

    /// Type `text` where the caret is.
    pub(super) fn insert(&mut self, text: &str) {
        self.text.insert(text);
        self.follow.set(true);
    }

    pub(super) fn key(&mut self, key: &Keystroke, cx: &mut Context<Palette>) -> Typed {
        let (ctrl, shift) = (key.modifiers.control, key.modifiers.shift);
        let command = ctrl || key.modifiers.alt || key.modifiers.platform;
        let altgr = ctrl && key.modifiers.alt && !key.modifiers.platform;
        let field = &mut self.text;
        let aim = self.aim.take();
        match key.key.as_str() {
            "backspace" if ctrl => field.backspace_word(),
            "backspace" => field.backspace(),
            "delete" if ctrl => field.delete_word(),
            "delete" => field.delete(),
            "left" if ctrl => field.word_left(shift),
            "left" => field.left(shift),
            "right" if ctrl => field.word_right(shift),
            "right" => field.right(shift),
            "home" if ctrl => field.move_to(0, shift),
            "home" => field.home(shift),
            "end" if ctrl => field.move_to(usize::MAX, shift),
            "end" => field.end(shift),
            "up" if self.lines => self.vertical(-1.0, aim, shift),
            "down" if self.lines => self.vertical(1.0, aim, shift),
            "enter" if self.lines && !command => field.insert("\n"),
            "a" if ctrl && !altgr => field.select_all(),
            "z" if ctrl && shift && !altgr => field.redo(),
            "z" if ctrl && !altgr => field.undo(),
            "y" if ctrl && !altgr => field.redo(),
            "c" | "x" if ctrl && !altgr => {
                if !field.selected().is_empty() {
                    cx.write_clipboard(
                        ClipboardKind::Standard,
                        ClipboardItem::new_string(field.selected().to_owned()),
                    );
                    if key.key == "x" {
                        field.delete();
                    }
                }
            }
            "v" if ctrl && !altgr => {
                if let Some(text) = cx
                    .read_clipboard(ClipboardKind::Standard)
                    .and_then(|item| item.text())
                {
                    field.insert(&text);
                }
            }
            // GPUI names the space key and gives it no typed character.
            "space" if !command => field.insert(" "),
            _ => match key.key_char.as_deref() {
                Some(typed) if (!command || altgr) && !typed.chars().any(char::is_control) => {
                    field.insert(typed);
                }
                _ => return Typed::Ignored,
            },
        }
        self.follow.set(true);
        Typed::Taken
    }

    /// Up or down a line as it is on screen, wrapped or not.
    fn vertical(&mut self, lines: f32, aim: Option<Pixels>, extend: bool) {
        let painted = self.painted.borrow().clone();
        let Some(layout) = painted.filter(|_| !self.text.text().is_empty()) else {
            return;
        };
        let Some(caret) = layout.position_for_index(self.text.caret()) else {
            return;
        };
        let x = aim.unwrap_or(caret.x);
        // From the middle of a line, so rounding can't leave it on the one it is on.
        let y = caret.y + layout.line_height() * (lines + 0.5);
        let to = if y < layout.bounds().top() {
            0
        } else if y > layout.bounds().bottom() {
            self.text.text().len()
        } else {
            at(&layout, point(x, y))
        };
        self.text.move_to(to, extend);
        self.aim = Some(x);
    }

    pub(super) fn pressed(&mut self, event: &MouseDownEvent) {
        let Some(to) = self.under(event.position) else {
            return;
        };
        match event.click_count {
            1 => self.text.move_to(to, event.modifiers.shift),
            2 => self.text.select_word(to),
            _ => self.text.select_all(),
        }
    }

    /// The pointer moved with the button down: the selection follows it. Whether it changed.
    pub(super) fn dragged(&mut self, event: &MouseMoveEvent) -> bool {
        let Some(to) = self.under(event.position) else {
            return false;
        };
        let moved = to != self.text.caret();
        self.text.move_to(to, true);
        self.follow.set(true);
        moved
    }

    fn under(&self, position: Point<Pixels>) -> Option<usize> {
        let painted = self.painted.borrow();
        let layout = painted.as_ref()?;
        Some(match self.text.text().is_empty() {
            true => 0,
            false => at(layout, position),
        })
    }

    /// The field in its box. `focused`: it has the caret, and its ring.
    pub(super) fn draw(&self, id: impl Into<ElementId>, focused: bool) -> gpui::Stateful<Div> {
        let text = self.text.text();
        let shown = match text.is_empty() {
            true => SharedString::from(EMPTY),
            false => SharedString::from(text.to_owned()),
        };
        let selection = self.text.selection();
        let coloured = (self.lines.then(|| spans(text)).into_iter().flatten())
            .map(|span| (span, HighlightStyle::color(rgba(PLACEHOLDER).into())));
        let selected = (focused && !selection.is_empty()).then(|| {
            let style = HighlightStyle {
                background_color: Some(rgba(SELECTED).into()),
                ..HighlightStyle::default()
            };
            (selection, style)
        });
        let styled = StyledText::new(shown).with_highlights(combine_highlights(coloured, selected));
        let layout = styled.layout().clone();
        let caret = canvas(|_, _, _| (), {
            let (painted, follow) = (self.painted.clone(), self.follow.clone());
            let (scroll, caret) = (self.scroll.clone(), self.text.caret());
            move |_, (), window, _| {
                if let Some(origin) = focused.then(|| layout.position_for_index(caret)).flatten() {
                    let bar = Bounds::new(origin, size(px(CARET), layout.line_height()));
                    window.paint_quad(fill(bar, rgba(TEXT)));
                    if follow.replace(false) && into_view(&scroll, bar) {
                        window.request_animation_frame();
                    }
                }
                *painted.borrow_mut() = Some(layout);
            }
        });
        let hint = text.is_empty().then(|| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .text_color(rgba(MUTED))
                .child(self.hint.clone())
        });
        div()
            .id(id.into())
            .flex_1()
            .min_w_0()
            .cursor_text()
            .rounded(px(10.0))
            .bg(rgba(SOFT))
            .border_1()
            .border_color(rgba(if focused { RING } else { KEYCAP }))
            .text_size(px(14.0))
            .line_height(px(20.0))
            .child(
                div()
                    .id("text")
                    .size_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .track_scroll(&self.scroll)
                    .map(|area| match self.lines {
                        true => area.overflow_y_scroll(),
                        false => area.overflow_x_scroll().whitespace_nowrap(),
                    })
                    .child(
                        div()
                            .relative()
                            .map(|inner| match self.lines {
                                true => inner.w_full(),
                                false => inner.flex_none().min_w_full(),
                            })
                            .child(styled)
                            .children(hint)
                            .child(caret.absolute().size_full().top_0().left_0()),
                    ),
            )
    }
}

fn at(layout: &TextLayout, position: Point<Pixels>) -> usize {
    match layout.index_for_position(position) {
        Ok(index) | Err(index) => index,
    }
}

/// Scroll `bar` into the view; whether it had to move.
fn into_view(scroll: &ScrollHandle, bar: Bounds<Pixels>) -> bool {
    const MARGIN: Pixels = px(6.0);
    let view = scroll.bounds();
    let short = |low: Pixels, high: Pixels, from: Pixels, to: Pixels| {
        if low < from + MARGIN {
            from + MARGIN - low
        } else if high > to - MARGIN {
            to - MARGIN - high
        } else {
            px(0.0)
        }
    };
    let by = point(
        short(bar.left(), bar.right(), view.left(), view.right()),
        short(bar.top(), bar.bottom(), view.top(), view.bottom()),
    );
    let most = scroll.max_offset();
    let was = scroll.offset();
    let now = point(
        (was.x + by.x).clamp(-most.x, px(0.0)),
        (was.y + by.y).clamp(-most.y, px(0.0)),
    );
    scroll.set_offset(now);
    now != was
}

/// Hand a field's box its mouse: a press puts the caret, a drag selects.
pub(super) fn mouse(
    drawn: gpui::Stateful<Div>,
    cx: &mut Context<Palette>,
    field: impl Fn(&mut Palette, bool) -> Option<&mut Field> + Clone + 'static,
) -> gpui::Stateful<Div> {
    let pressed = field.clone();
    drawn
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                if let Some(field) = pressed(this, true) {
                    field.pressed(event);
                    cx.notify();
                }
            }),
        )
        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            if event.pressed_button == Some(MouseButton::Left)
                && field(this, false).is_some_and(|field| field.dragged(event))
            {
                cx.notify();
            }
        }))
}
