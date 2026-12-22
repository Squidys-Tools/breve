//! What a reader leaves out because it stands alone: Windows' reader skips a line that is one
//! brace and a cell that is one digit, but reads either beside a word. [`Alone::on`] sets each next
//! to a word that was read, for the reader to try again, and [`Alone::found`] puts the answers back
//! where they stood.

use super::{Area, Grey, Word, median};

/// More marks than this and it is a photo or a drawing, not text.
const MOST: usize = 200;

/// The second picture for the reader, and what is on it.
#[derive(Debug)]
pub struct Alone {
    pub picture: Grey,
    /// Where each mark was, in the order of the second picture's rows.
    marks: Vec<Area>,
    /// The height of its rows, and the word that begins each of them.
    row: u32,
    beside: String,
}

impl Alone {
    /// The marks the size of a letter or a few on `picture`, which is as [`super::prepare`] makes
    /// it, that are in none of `lines`; `None` if there are none, or no word to set them beside.
    pub fn on(picture: &Grey, lines: &[Vec<Word>]) -> Option<Alone> {
        let words = || lines.iter().flatten();
        let height = median(words().map(|word| word.height))?;
        let marks = marks(picture, height, words())?;
        let beside = (words().filter(|word| word.text.chars().all(char::is_alphabetic)))
            .filter(|word| word.letters() >= 3)
            .min_by_key(|word| word.letters())?;
        let name = beside.text.clone();
        let beside = area_of(beside, picture)?;

        let gap = (height * 0.8) as u32;
        let widest = marks.iter().map(|mark| mark.width).max()?;
        let tallest = (marks.iter().map(|mark| mark.height).max()?).max(beside.height);
        let row = tallest * 2;
        let begins = gap * 3 + beside.width;
        let ground = *picture.pixels.first()?;
        let mut again = Grey {
            width: begins + widest + gap * 2,
            height: row * marks.len() as u32,
            pixels: Vec::new(),
        };
        again.pixels = vec![ground; again.width as usize * again.height as usize];
        for (top, mark) in (0..).step_by(row as usize).zip(&marks) {
            for (part, left) in [(&beside, gap * 2), (mark, begins)] {
                copy(
                    picture,
                    part,
                    &mut again,
                    left,
                    top + (row - part.height) / 2,
                );
            }
        }
        Some(Alone {
            picture: again,
            marks,
            row,
            beside: name,
        })
    }

    /// The numbers and brackets among the reader's `lines` for the second picture, each a line of
    /// its own where it was on the first. Anything else is as likely an icon.
    pub fn found(&self, lines: Vec<Vec<Word>>) -> Vec<Vec<Word>> {
        let mut texts = vec![String::new(); self.marks.len()];
        let mut words: Vec<Word> = lines.into_iter().flatten().collect();
        words.sort_by(|a, b| a.left.total_cmp(&b.left));
        for word in words {
            let row = (word.middle() / self.row as f32) as usize;
            if let Some(text) = texts.get_mut(row) {
                text.push_str(&word.text);
            }
        }
        (texts.iter().zip(&self.marks))
            .filter_map(|(text, mark)| Some((text.strip_prefix(&self.beside)?, mark)))
            .filter(|(text, _)| {
                text.contains(|letter: char| letter.is_ascii_digit() || "{}()[]".contains(letter))
                    && !text.contains(char::is_alphabetic)
            })
            .map(|(text, mark)| {
                vec![Word {
                    text: text.into(),
                    left: mark.left as f32,
                    top: mark.top as f32,
                    width: mark.width as f32,
                    height: mark.height as f32,
                }]
            })
            .collect()
    }
}

fn area_of(word: &Word, picture: &Grey) -> Option<Area> {
    let (left, top) = (word.left.max(0.0) as u32, word.top.max(0.0) as u32);
    let right = (word.right().ceil() as u32).min(picture.width);
    let bottom = ((word.top + word.height).ceil() as u32).min(picture.height);
    Some(Area {
        left,
        top,
        width: right.checked_sub(left).filter(|width| *width > 0)?,
        height: bottom.checked_sub(top).filter(|height| *height > 0)?,
    })
}

/// `part` of `from` onto `to`, where it has room.
fn copy(from: &Grey, part: &Area, to: &mut Grey, left: u32, top: u32) {
    let across = part.width as usize;
    let rows = (from.pixels.chunks_exact(from.width as usize)).skip(part.top as usize);
    let onto = (to.pixels.chunks_exact_mut(to.width as usize)).skip(top as usize);
    for (row, onto) in rows.take(part.height as usize).zip(onto) {
        let row = &row[part.left as usize..][..across];
        onto[left as usize..][..across].copy_from_slice(row);
    }
}

/// The marks outside every word, a letter's to three letters' size where words are `height` high.
fn marks<'a>(
    picture: &Grey,
    height: f32,
    words: impl Iterator<Item = &'a Word>,
) -> Option<Vec<Area>> {
    let words: Vec<Area> = words.filter_map(|word| area_of(word, picture)).collect();
    let mut marks: Vec<Area> = Vec::new();
    for shape in shapes(picture) {
        let fits = shape.height as f32 <= height * 1.6 && shape.width as f32 <= height * 2.5;
        if fits && !words.iter().any(|word| overlap(word, &shape)) {
            marks.push(shape);
        }
        if marks.len() > MOST {
            return None;
        }
    }
    marks.sort_by_key(|mark| mark.left);
    // The letters of "});" or "42", side by side.
    let mut joined: Vec<Area> = Vec::new();
    for mark in marks {
        let beside = joined.iter_mut().find(|before| {
            let gap = mark.left.saturating_sub(before.left + before.width);
            gap as f32 <= height / 2.0
                && mark.top < before.top + before.height
                && before.top < mark.top + mark.height
        });
        match beside {
            Some(before) => *before = around(before, &mark),
            None => joined.push(mark),
        }
    }
    joined.retain(|mark| {
        let (across, high) = (mark.width as f32, mark.height as f32);
        high >= height * 0.5 && high <= height * 1.6 && across <= height * 2.5
    });
    joined.sort_by_key(|mark| (mark.top, mark.left));
    (!joined.is_empty()).then_some(joined)
}

fn overlap(a: &Area, b: &Area) -> bool {
    a.left < b.left + b.width
        && b.left < a.left + a.width
        && a.top < b.top + b.height
        && b.top < a.top + a.height
}

fn around(a: &Area, b: &Area) -> Area {
    let (left, top) = (a.left.min(b.left), a.top.min(b.top));
    Area {
        left,
        top,
        width: (a.left + a.width).max(b.left + b.width) - left,
        height: (a.top + a.height).max(b.top + b.height) - top,
    }
}

/// The rectangle round each patch of touching dark pixels.
fn shapes(picture: &Grey) -> Vec<Area> {
    let across = picture.width as usize;
    // Dim brackets count: anything well below the ground's shade, which the margin has.
    let ground = picture.pixels.first().copied().unwrap_or(255);
    let ink = (u32::from(ground) * 5 / 8) as u8;
    let mut left_over: Vec<bool> = picture.pixels.iter().map(|pixel| *pixel < ink).collect();
    let mut shapes = Vec::new();
    let mut next = Vec::new();
    for start in 0..left_over.len() {
        if !std::mem::take(&mut left_over[start]) {
            continue;
        }
        next.push(start);
        let (mut left, mut right) = (start % across, start % across);
        let (top, mut bottom) = (start / across, start / across);
        while let Some(at) = next.pop() {
            let (x, y) = (at % across, at / across);
            left = left.min(x);
            right = right.max(x);
            bottom = bottom.max(y);
            for y in y.saturating_sub(1)..=(y + 1).min(picture.height as usize - 1) {
                for x in x.saturating_sub(1)..=(x + 1).min(across - 1) {
                    if std::mem::take(&mut left_over[y * across + x]) {
                        next.push(y * across + x);
                    }
                }
            }
        }
        shapes.push(Area {
            left: left as u32,
            top: top as u32,
            width: (right - left + 1) as u32,
            height: (bottom - top + 1) as u32,
        });
    }
    shapes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(left: u32, top: u32, width: u32, height: u32) -> Area {
        Area {
            left,
            top,
            width,
            height,
        }
    }

    fn picture(ink: &[Area]) -> Grey {
        let mut pixels = vec![255; 200 * 160];
        for area in ink {
            for y in area.top..area.top + area.height {
                let row = (y * 200 + area.left) as usize;
                pixels[row..row + area.width as usize].fill(0);
            }
        }
        Grey {
            width: 200,
            height: 160,
            pixels,
        }
    }

    fn word(text: &str, area: Area) -> Word {
        Word {
            text: text.into(),
            left: area.left as f32,
            top: area.top as f32,
            width: area.width as f32,
            height: area.height as f32,
        }
    }

    #[test]
    fn a_brace_and_a_number_left_out_are_set_beside_a_word_and_put_back() {
        let total = area(20, 20, 60, 20);
        let brace = area(20, 50, 8, 22);
        // "42", two shapes, and beyond them a dot, a rule and a picture, which are no letters.
        let number = [area(150, 20, 10, 18), area(163, 20, 10, 18)];
        let others = [
            area(100, 60, 3, 3),
            area(20, 85, 160, 2),
            area(20, 95, 60, 60),
        ];
        let picture = picture(&[&[total, brace], &number[..], &others[..]].concat());
        let alone = Alone::on(&picture, &[vec![word("total", total)]]).unwrap();
        let both = area(150, 20, 23, 18);
        assert_eq!(alone.marks, [both, brace]);

        // On the second picture each stands beside the word.
        let on = shapes(&alone.picture);
        assert_eq!(on.iter().filter(|shape| shape.width == 60).count(), 2);
        assert_eq!(on.len(), 5);

        let second = |text: &str, row: u32, left: u32| {
            word(text, area(left, row * alone.row + alone.row / 3, 10, 20))
        };
        let lines = vec![
            vec![second("total", 0, 20), second("42", 0, 120)],
            // Read as one word.
            vec![second("total}", 1, 20)],
        ];
        assert_eq!(
            alone.found(lines),
            [vec![word("42", both)], vec![word("}", brace)]]
        );
        let icon = vec![vec![second("total", 0, 20), second("O", 0, 120)]];
        assert_eq!(alone.found(icon), Vec::<Vec<Word>>::new());
    }

    #[test]
    fn nothing_left_out_needs_no_second_picture() {
        let total = area(20, 20, 60, 20);
        let read = [vec![word("total", total)]];
        assert!(Alone::on(&picture(&[total]), &read).is_none());
        assert!(Alone::on(&picture(&[total]), &[]).is_none());
    }
}
