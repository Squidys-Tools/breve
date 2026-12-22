//! A field to type text into, on one line or many: the caret, the selection, moving by character,
//! word and line, and undo. Where a line wraps is the view's to know, so it moves the caret up and
//! down itself, through [`TextField::move_to`].

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// How many edits undo goes back.
const UNDO: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    text: String,
    /// Byte offsets, always between characters. The selection runs between them.
    caret: usize,
    anchor: usize,
}

/// What the last edit was: letters typed in a row are undone together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Last {
    #[default]
    Other,
    Typed,
}

#[derive(Clone, Debug, Default)]
pub struct TextField {
    now: State,
    undo: Vec<State>,
    redo: Vec<State>,
    last: Last,
    /// Takes line breaks.
    lines: bool,
}

impl TextField {
    /// A field on one line, with the caret after `text`.
    pub fn line(text: &str) -> TextField {
        TextField {
            now: State {
                text: text.to_owned(),
                caret: text.len(),
                anchor: text.len(),
            },
            ..TextField::default()
        }
    }

    /// A field of many lines, with the caret after `text`.
    pub fn lines(text: &str) -> TextField {
        TextField {
            lines: true,
            ..TextField::line(text)
        }
    }

    pub fn text(&self) -> &str {
        &self.now.text
    }

    pub fn caret(&self) -> usize {
        self.now.caret
    }

    pub fn selection(&self) -> Range<usize> {
        self.now.caret.min(self.now.anchor)..self.now.caret.max(self.now.anchor)
    }

    pub fn selected(&self) -> &str {
        &self.now.text[self.selection()]
    }

    /// Type `typed` over the selection. Every line break becomes `\n`; a one-line field takes the
    /// first line only.
    pub fn insert(&mut self, typed: &str) {
        let typed = typed.replace("\r\n", "\n").replace('\r', "\n");
        let kept: String = match self.lines {
            true => typed,
            false => typed.lines().next().unwrap_or_default().to_owned(),
        };
        let kept: String = (kept.chars())
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect();
        if kept.is_empty() && self.selection().is_empty() {
            return;
        }
        let letter = kept.chars().count() == 1 && self.selection().is_empty();
        // A space ends the run, so undo goes back a word at a time.
        let typed = match letter && kept != " " && kept != "\n" {
            true => Last::Typed,
            false => Last::Other,
        };
        if self.last != Last::Typed || typed != Last::Typed {
            self.remember();
        }
        self.last = typed;
        self.replace(self.selection(), &kept);
    }

    pub fn backspace(&mut self) {
        self.remove(self.before(self.now.caret));
    }

    pub fn delete(&mut self) {
        self.remove(self.after(self.now.caret));
    }

    pub fn backspace_word(&mut self) {
        self.remove(self.word_before(self.now.caret));
    }

    pub fn delete_word(&mut self) {
        self.remove(self.word_after(self.now.caret));
    }

    /// Left: with a selection and no Shift, the caret lands at its start.
    pub fn left(&mut self, extend: bool) {
        let to = match (extend, self.selection()) {
            (false, range) if !range.is_empty() => range.start,
            _ => self.before(self.now.caret),
        };
        self.move_to(to, extend);
    }

    pub fn right(&mut self, extend: bool) {
        let to = match (extend, self.selection()) {
            (false, range) if !range.is_empty() => range.end,
            _ => self.after(self.now.caret),
        };
        self.move_to(to, extend);
    }

    pub fn word_left(&mut self, extend: bool) {
        self.move_to(self.word_before(self.now.caret), extend);
    }

    pub fn word_right(&mut self, extend: bool) {
        self.move_to(self.word_after(self.now.caret), extend);
    }

    /// To the start of the line the caret is on.
    pub fn home(&mut self, extend: bool) {
        let before = &self.now.text[..self.now.caret];
        self.move_to(before.rfind('\n').map_or(0, |at| at + 1), extend);
    }

    pub fn end(&mut self, extend: bool) {
        let after = &self.now.text[self.now.caret..];
        let to = after.find('\n').unwrap_or(after.len());
        self.move_to(self.now.caret + to, extend);
    }

    pub fn select_all(&mut self) {
        self.now.anchor = 0;
        self.now.caret = self.now.text.len();
        self.last = Last::Other;
    }

    /// Select the word at `at`, as a double click does.
    pub fn select_word(&mut self, at: usize) {
        let at = self.floor(at);
        let word = (self.now.text.split_word_bound_indices())
            .find(|(start, word)| (*start..start + word.len()).contains(&at));
        if let Some((start, word)) = word {
            self.now.anchor = start;
            self.now.caret = start + word.len();
            self.last = Last::Other;
        }
    }

    /// Put the caret at `at`, keeping the other end of the selection with `extend`.
    pub fn move_to(&mut self, at: usize, extend: bool) {
        self.now.caret = self.floor(at);
        if !extend {
            self.now.anchor = self.now.caret;
        }
        self.last = Last::Other;
    }

    pub fn undo(&mut self) {
        if let Some(back) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.now, back));
            self.last = Last::Other;
        }
    }

    pub fn redo(&mut self) {
        if let Some(forward) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.now, forward));
            self.last = Last::Other;
        }
    }

    /// Remove the selection, or without one what is between the caret and `to`.
    fn remove(&mut self, to: usize) {
        let range = match self.selection() {
            range if range.is_empty() => to.min(self.now.caret)..to.max(self.now.caret),
            range => range,
        };
        if range.is_empty() {
            return;
        }
        self.remember();
        self.last = Last::Other;
        self.replace(range, "");
    }

    fn replace(&mut self, range: Range<usize>, with: &str) {
        self.now.text.replace_range(range.clone(), with);
        self.now.caret = range.start + with.len();
        self.now.anchor = self.now.caret;
    }

    fn remember(&mut self) {
        self.redo.clear();
        self.undo.push(self.now.clone());
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
    }

    fn floor(&self, at: usize) -> usize {
        self.now.text.floor_char_boundary(at)
    }

    fn before(&self, at: usize) -> usize {
        let last = self.now.text[..at].grapheme_indices(true).next_back();
        last.map_or(0, |(start, _)| start)
    }

    fn after(&self, at: usize) -> usize {
        at + (self.now.text[at..].graphemes(true).next()).map_or(0, str::len)
    }

    fn word_before(&self, at: usize) -> usize {
        let last = self.now.text[..at].unicode_word_indices().next_back();
        last.map_or(0, |(start, _)| start)
    }

    fn word_after(&self, at: usize) -> usize {
        let rest = &self.now.text[at..];
        let next = (rest.unicode_word_indices()).find(|(start, _)| *start > 0);
        next.map_or(self.now.text.len(), |(start, _)| at + start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_takes_the_first_line_pasted_and_lines_take_them_all() {
        let mut line = TextField::line("");
        line.insert("one\r\ntwo");
        assert_eq!(line.text(), "one");
        let mut lines = TextField::lines("");
        lines.insert("one\r\ntwo\rthree\u{7}");
        assert_eq!(lines.text(), "one\ntwo\nthree");
        assert_eq!(lines.caret(), lines.text().len());
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut field = TextField::line("hello world");
        field.word_left(true);
        assert_eq!(field.selected(), "world");
        field.insert("there");
        assert_eq!(field.text(), "hello there");
        field.select_word(1);
        assert_eq!(field.selected(), "hello");
        field.backspace();
        assert_eq!(field.text(), " there");
    }

    #[test]
    fn home_and_end_stay_on_their_line() {
        let mut field = TextField::lines("one\ntwo\nthree");
        field.move_to(5, false);
        field.home(false);
        assert_eq!(field.caret(), 4);
        field.end(true);
        assert_eq!(field.selected(), "two");
    }

    #[test]
    fn a_character_is_what_reads_as_one() {
        let mut field = TextField::line("a👩‍👩‍👧é");
        field.backspace();
        field.left(false);
        assert_eq!(field.caret(), 1);
        field.delete();
        assert_eq!(field.text(), "a");
        field.move_to(99, false);
        assert_eq!(field.caret(), 1);
    }

    #[test]
    fn words_are_moved_over_and_removed_whole() {
        let mut field = TextField::lines("one, two\nthree");
        field.word_left(false);
        assert_eq!(field.caret(), 9);
        field.word_left(false);
        field.word_left(false);
        assert_eq!(field.caret(), 0);
        field.word_right(false);
        assert_eq!(field.caret(), 5);
        field.delete_word();
        assert_eq!(field.text(), "one, three");
        field.backspace_word();
        assert_eq!(field.text(), "three");
    }

    #[test]
    fn undo_goes_back_a_word_and_redo_forward() {
        let mut field = TextField::line("");
        for letter in "hi you".chars() {
            field.insert(&letter.to_string());
        }
        field.undo();
        assert_eq!(field.text(), "hi ");
        field.undo();
        field.undo();
        assert_eq!(field.text(), "");
        field.undo();
        field.redo();
        assert_eq!(field.text(), "hi");
        field.insert("!");
        field.redo();
        assert_eq!(field.text(), "hi!");
    }
}
