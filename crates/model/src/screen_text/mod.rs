//! Text read off a picture of the screen (the Copy text kit). The system's reader wants large
//! dark letters on a light ground, which [`prepare`] makes of what was picked; it answers with
//! words and where they are, which [`compose`] puts back together as they stood: a row a line,
//! columns apart, code indented, paragraphs parted.

mod alone;
#[cfg(test)]
mod tests;

pub use alone::Alone;

/// A word as the reader found it, in the pixels of the picture it was given.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Word {
    fn right(&self) -> f32 {
        self.left + self.width
    }

    fn middle(&self) -> f32 {
        self.top + self.height / 2.0
    }

    fn letters(&self) -> usize {
        self.text.chars().count()
    }
}

/// A picture in shades of grey: top-down rows, a byte a pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grey {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// A rectangle of a picture, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// The shortest side of a drag that picks something, in logical pixels: less is a click.
const SMALLEST: f32 = 4.0;

/// What a drag between two corners picks of a picture `picture` pixels large that covers a window
/// `window` logical pixels large; `None` for a click.
pub fn picked(
    from: (f32, f32),
    to: (f32, f32),
    window: (f32, f32),
    picture: (u32, u32),
) -> Option<Area> {
    let side = |a: f32, b: f32, across: f32, pixels: u32| {
        let (near, far) = (a.min(b).max(0.0), a.max(b).min(across));
        (far - near >= SMALLEST).then(|| {
            let scale = pixels as f32 / across;
            let first = ((near * scale).floor() as u32).min(pixels);
            let last = ((far * scale).ceil() as u32).min(pixels);
            (first, last - first)
        })
    };
    let (left, width) = side(from.0, to.0, window.0, picture.0)?;
    let (top, height) = side(from.1, to.1, window.1, picture.1)?;
    (width > 0 && height > 0).then_some(Area {
        left,
        top,
        width,
        height,
    })
}

/// `area` of a picture `width` pixels wide, B, G, R, A bytes, in grey.
pub fn grey(bgra: &[u8], width: u32, area: Area) -> Grey {
    let row = width as usize * 4;
    let (left, across) = (area.left as usize * 4, area.width as usize * 4);
    let pixels = (bgra.chunks_exact(row.max(1)))
        .skip(area.top as usize)
        .take(area.height as usize)
        .flat_map(|row| row.get(left..left + across).unwrap_or_default().chunks(4))
        .map(|pixel| match *pixel {
            [b, g, r, _] => {
                ((u32::from(b) * 29 + u32::from(g) * 150 + u32::from(r) * 77) >> 8) as u8
            }
            _ => 0,
        })
        .collect();
    Grey {
        width: area.width,
        height: area.height,
        pixels,
    }
}

/// Ground added round the picture: readers miss letters that touch its edge.
const MARGIN: u32 = 12;

/// Dark letters on a light ground, whichever they were, across the whole range of greys, with a
/// margin of the ground's own shade.
pub fn prepare(mut picture: Grey) -> Grey {
    let mut counts = [0usize; 256];
    for pixel in &picture.pixels {
        counts[usize::from(*pixel)] += 1;
    }
    let darkest = counts.iter().position(|count| *count > 0).unwrap_or(0) as u32;
    let lightest = counts.iter().rposition(|count| *count > 0).unwrap_or(255) as u32;
    let range = (lightest - darkest).max(1);
    let total: u64 = picture.pixels.iter().map(|pixel| u64::from(*pixel)).sum();
    // The ground is most of a picture of text, so its shade is near the average.
    let average = total / (picture.pixels.len() as u64).max(1);
    let dark = average * 2 < u64::from(darkest + lightest);
    let shade = |pixel: u8| {
        let stretched = ((u32::from(pixel) - darkest) * 255 / range) as u8;
        if dark { 255 - stretched } else { stretched }
    };
    let ground = (0u8..=255)
        .max_by_key(|pixel| counts[usize::from(*pixel)])
        .filter(|_| !picture.pixels.is_empty())
        .map_or(255, shade);
    for pixel in &mut picture.pixels {
        *pixel = shade(*pixel);
    }
    let (width, height) = (picture.width + 2 * MARGIN, picture.height + 2 * MARGIN);
    let mut pixels = vec![ground; width as usize * height as usize];
    let rows = (pixels.chunks_exact_mut(width as usize)).skip(MARGIN as usize);
    let across = picture.width as usize;
    for (to, from) in rows.zip(picture.pixels.chunks_exact(across.max(1))) {
        to[MARGIN as usize..MARGIN as usize + across].copy_from_slice(from);
    }
    Grey {
        width,
        height,
        pixels,
    }
}

/// Past this, a picture's letters are large enough and enlarging it only takes longer.
const LARGE: u32 = 2600;

/// How much to enlarge a `width` by `height` picture for a reader that takes sides up to `most`:
/// twice, since text on a screen is about half the size readers are made for.
pub fn enlarge(width: u32, height: u32, most: u32) -> f32 {
    let side = width.max(height).max(1);
    let wanted = if side <= LARGE { 2.0 } else { 1.0 };
    f32::min(wanted, most as f32 / side as f32)
}

struct Row {
    words: Vec<Word>,
    middle: f32,
    height: f32,
}

impl Row {
    fn new(words: Vec<Word>) -> Option<Row> {
        Some(Row {
            middle: median(words.iter().map(Word::middle))?,
            height: median(words.iter().map(|word| word.height))?,
            words,
        })
    }

    fn left(&self) -> f32 {
        (self.words.iter())
            .map(|word| word.left)
            .fold(f32::INFINITY, f32::min)
    }
}

/// The middle value, the lower of two.
fn median(values: impl Iterator<Item = f32>) -> Option<f32> {
    let mut values: Vec<f32> = values.collect();
    values.sort_by(f32::total_cmp);
    values.get(values.len().checked_sub(1)? / 2).copied()
}

/// The words' text, laid out as they were. `lines` are the reader's own, which end where a wide gap
/// is: those at one height are one row. Without `breaks` a paragraph is a single line.
pub fn compose(lines: Vec<Vec<Word>>, breaks: bool) -> String {
    let rows = rows(lines);
    let advance = letter_width(&rows);
    let pitch = median(rows.windows(2).map(|pair| pair[1].middle - pair[0].middle));
    let edge = rows.iter().map(Row::left).fold(f32::INFINITY, f32::min);
    let mut out = String::new();
    let mut above: Option<&Row> = None;
    for row in &rows {
        let text = row_text(row, advance);
        let apart = match (above, pitch) {
            (Some(above), Some(pitch)) => (row.middle - above.middle) / pitch.max(1.0),
            _ => 1.0,
        };
        if above.is_some() {
            if apart > 1.6 {
                out.push_str("\n\n");
            } else if breaks {
                out.push('\n');
            } else {
                run_on(&mut out, &text);
            }
        }
        if breaks && let Some(advance) = advance {
            let indent = ((row.left() - edge) / advance).round() as usize;
            out.extend(std::iter::repeat_n(' ', indent));
        }
        out.push_str(&text);
        above = Some(row);
    }
    out
}

/// The reader's lines as rows, top to bottom, each one's words left to right.
fn rows(lines: Vec<Vec<Word>>) -> Vec<Row> {
    let mut lines: Vec<Row> = lines.into_iter().filter_map(Row::new).collect();
    lines.sort_by(|a, b| a.middle.total_cmp(&b.middle));
    let mut rows: Vec<Row> = Vec::new();
    for line in lines {
        match rows.last_mut() {
            Some(row) if line.middle - row.middle < row.height.min(line.height) / 2.0 => {
                row.words.extend(line.words);
            }
            Some(_) | None => rows.push(line),
        }
    }
    for row in &mut rows {
        row.words.sort_by(|a, b| a.left.total_cmp(&b.left));
    }
    rows
}

/// How much a letter's width may vary, against its average, in text of one letter width (code, a
/// terminal). Other fonts vary by a tenth or more.
const EVEN: f32 = 0.045;

/// From one letter to the next where they are all as wide; `None` in any other font.
fn letter_width(rows: &[Row]) -> Option<f32> {
    let widths: Vec<f32> = (rows.iter().flat_map(|row| &row.words))
        .filter(|word| word.letters() >= 3)
        .map(|word| word.width / word.letters() as f32)
        .collect();
    if widths.len() < 5 {
        return None;
    }
    let count = widths.len() as f32;
    let average = widths.iter().sum::<f32>() / count;
    let variance = widths.iter().map(|w| (w - average).powi(2)).sum::<f32>() / count;
    if variance.sqrt() >= average * EVEN {
        return None;
    }
    // A word's box is its ink, a little less than its letters' widths; from where one word begins
    // to where the next does is all of them and, mostly, a single space.
    let begins = rows
        .iter()
        .flat_map(|row| row.words.windows(2))
        .map(|pair| {
            let letters = pair[0].letters() as f32 + 1.0;
            (pair[1].left - pair[0].left) / letters
        });
    Some(median(begins).unwrap_or(average).max(average))
}

fn row_text(row: &Row, advance: Option<f32>) -> String {
    let mut out = String::new();
    let mut before: Option<&Word> = None;
    for word in &row.words {
        if let Some(before) = before {
            let gap = word.left - before.right();
            match advance {
                _ if gap <= 0.0 || unspaced(&before.text, &word.text) => {}
                Some(advance) => {
                    // By the ink between them, which a narrow letter's sides widen, or by where
                    // each begins, which a letter misread as two throws off: the fewer.
                    let begins = (word.left - before.left) / advance - before.letters() as f32;
                    // Less than most of a letter is no space: Windows' reader parts "total(".
                    let gap = gap / advance;
                    if gap >= 0.75 {
                        let spaces = gap.min(begins).round().max(1.0) as usize;
                        out.extend(std::iter::repeat_n(' ', spaces));
                    }
                }
                // Another column: a tab, so a table pastes into a spreadsheet's cells.
                None if gap > row.height * 1.4 => out.push('\t'),
                None => out.push(' '),
            }
        }
        out.push_str(&word.text);
        before = Some(word);
    }
    out
}

/// Whether two words stand side by side with no space between, as in Chinese and Japanese, whose
/// readers answer with a word per character.
fn unspaced(before: &str, after: &str) -> bool {
    let wide = |letter: char| {
        matches!(u32::from(letter),
            0x3000..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff
            | 0xff00..=0xffef | 0x20000..=0x3ffff)
    };
    before.chars().next_back().is_some_and(wide) && after.chars().next().is_some_and(wide)
}

/// Make room at the end of `out` for the next line of its paragraph, `next`: a word split across
/// the two loses its hyphen.
fn run_on(out: &mut String, next: &str) {
    let lower = |letter: Option<char>| letter.is_some_and(char::is_lowercase);
    if let Some(start) = out.strip_suffix('-')
        && lower(start.chars().next_back())
        && lower(next.chars().next())
    {
        out.pop();
    } else if !unspaced(out, next) {
        out.push(' ');
    }
}
