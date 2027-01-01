//! The text field that has the keyboard. A browser would edit it for Coffee; here breve's own field does.

use model::text_field::TextField;
use smithay_client_toolkit::seat::keyboard::Modifiers;

/// What a field holds: its text, and its selection in the UTF-16 units that Coffee counts in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holds {
    pub text: String,
    pub start: u32,
    pub end: u32,
    /// The caret is at the start of the selection.
    pub backward: bool,
}

pub struct Editor {
    field: TextField,
    lines: bool,
}

impl Editor {
    pub fn new(holds: &Holds, lines: bool) -> Self {
        let field = match lines {
            true => TextField::lines(&holds.text),
            false => TextField::line(&holds.text),
        };
        let mut editor = Self { field, lines };
        editor.select(holds);
        editor
    }

    /// Take on what Coffee says the field holds. Undo goes on working unless it is another text altogether.
    pub fn follow(&mut self, holds: &Holds, lines: bool) {
        if self.lines != lines || self.field.text() != holds.text {
            *self = Self::new(holds, lines);
        } else if self.holds() != *holds {
            self.select(holds);
        }
    }

    fn select(&mut self, holds: &Holds) {
        let [start, end] = [holds.start, holds.end].map(|at| byte(&holds.text, at));
        let (from, to) = match holds.backward {
            true => (end, start),
            false => (start, end),
        };
        self.field.move_to(from, false);
        self.field.move_to(to, true);
    }

    pub fn holds(&self) -> Holds {
        let text = self.field.text();
        let selection = self.field.selection();
        let units = |at: usize| text[..at].encode_utf16().count() as u32;
        Holds {
            start: units(selection.start),
            end: units(selection.end),
            backward: !selection.is_empty() && self.field.caret() == selection.start,
            text: text.to_owned(),
        }
    }

    /// Let the field have a key. Gives what it holds now, or nothing if the key did nothing here, as when Delete is pressed
    /// at the end of the text: then the key is breve's.
    pub fn press(&mut self, key: &str, typed: Option<&str>, held: Modifiers) -> Option<Holds> {
        let before = self.holds();
        let (shift, field) = (held.shift, &mut self.field);
        match (key, held.ctrl) {
            _ if held.alt || held.logo => return None,
            ("left", false) => field.left(shift),
            ("left", true) => field.word_left(shift),
            ("right", false) => field.right(shift),
            ("right", true) => field.word_right(shift),
            ("home", false) => field.home(shift),
            ("end", false) => field.end(shift),
            ("backspace", false) => field.backspace(),
            ("backspace", true) => field.backspace_word(),
            ("delete", false) => field.delete(),
            ("delete", true) => field.delete_word(),
            ("a", true) => field.select_all(),
            ("z", true) if shift => field.redo(),
            ("z", true) => field.undo(),
            ("y", true) => field.redo(),
            ("enter", false) if self.lines => field.insert("\n"),
            ("enter" | "tab" | "escape", _) | (_, true) => return None,
            _ => field.insert(typed?),
        }
        let after = self.holds();
        (after != before).then_some(after)
    }
}

/// Where a place counted in UTF-16 units is in the text's bytes.
fn byte(text: &str, units: u32) -> usize {
    let mut left = units as usize;
    for (at, letter) in text.char_indices() {
        if left == 0 {
            return at;
        }
        left = left.saturating_sub(letter.len_utf16());
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holding(text: &str, start: u32, end: u32) -> Holds {
        Holds {
            text: text.into(),
            start,
            end,
            backward: false,
        }
    }

    fn held(shift: bool, ctrl: bool) -> Modifiers {
        Modifiers {
            shift,
            ctrl,
            ..Modifiers::default()
        }
    }

    #[test]
    fn places_are_counted_as_a_browser_counts_them() {
        let mut editor = Editor::new(&holding("a🎵b", 3, 3), false);
        let after = editor.press("backspace", None, held(false, false));
        assert_eq!(after, Some(holding("ab", 1, 1)));
        let after = editor.press("é", Some("é"), held(false, false));
        assert_eq!(after, Some(holding("aéb", 2, 2)));
    }

    #[test]
    fn a_selection_made_backwards_keeps_its_end() {
        let mut editor = Editor::new(&holding("song", 4, 4), false);
        let after = editor.press("left", None, held(true, false));
        let expected = Holds {
            backward: true,
            ..holding("song", 3, 4)
        };
        assert_eq!(after, Some(expected));
    }

    #[test]
    fn a_key_with_nothing_to_do_is_left_to_breve() {
        let mut editor = Editor::new(&holding("", 0, 0), false);
        for key in [
            "backspace",
            "delete",
            "left",
            "enter",
            "escape",
            "tab",
            "up",
        ] {
            assert_eq!(editor.press(key, None, held(false, false)), None, "{key}");
        }
        assert_eq!(editor.press("k", Some("\u{b}"), held(false, true)), None);
    }

    #[test]
    fn undo_outlives_coffee_saying_what_it_was_just_told() {
        let mut editor = Editor::new(&holding("", 0, 0), false);
        let typed = editor.press("a", Some("a"), held(false, false));
        editor.follow(&typed.clone().unwrap(), false);
        assert_eq!(typed, Some(holding("a", 1, 1)));
        let after = editor.press("z", None, held(false, true));
        assert_eq!(after, Some(holding("", 0, 0)));
    }
}
