use super::*;

/// A line of `text` in a font `advance` wide, 20 high, its words where they would be.
fn even(text: &str, top: f32, advance: f32) -> Vec<Word> {
    let mut words = Vec::new();
    let mut at = 0;
    for piece in text.split(' ') {
        let letters = piece.chars().count();
        if letters > 0 {
            words.push(word(
                piece,
                at as f32 * advance,
                top,
                letters as f32 * advance,
            ));
        }
        at += letters + 1;
    }
    words
}

fn word(text: &str, left: f32, top: f32, width: f32) -> Word {
    Word {
        text: text.into(),
        left,
        top,
        width,
        height: 20.0,
    }
}

/// A line of a font whose letters differ, by a pattern of widths.
fn uneven(text: &str, left: f32, top: f32) -> Vec<Word> {
    let mut at = left;
    (text.split(' '))
        .map(|piece| {
            let width: f32 = (piece.bytes())
                .map(|letter| 7.0 + f32::from(letter % 5) * 2.0)
                .sum();
            let word = word(piece, at, top, width);
            at += width + 6.0;
            word
        })
        .collect()
}

#[test]
fn code_keeps_its_indentation_its_gaps_and_its_blank_lines() {
    let code = [
        "fn main() {",
        "    let total = count;",
        "    if total > limit {",
        "        return;   // enough",
        "",
        "    }",
        "}",
    ];
    let lines = (code.iter().enumerate())
        .map(|(row, text)| even(text, row as f32 * 30.0, 12.0))
        .collect();
    assert_eq!(compose(lines, true), code.join("\n"));
}

#[test]
fn a_few_short_words_are_enough_to_know_code() {
    let code = [
        "if done {",
        "    let sum = add(one, two);",
        "    return sum;",
        "}",
    ];
    let lines = (code.iter().enumerate())
        .map(|(row, text)| even(text, row as f32 * 30.0, 12.0))
        .collect();
    assert_eq!(compose(lines, true), code.join("\n"));
}

#[test]
fn a_narrow_letters_sides_are_no_second_space() {
    let mut line = even("let next = first.max(count) -> done", 0.0, 12.0);
    // The ink of the bracket ends early and that of the arrow begins late.
    line[3].width -= 3.0;
    line[4].left += 4.0;
    line[4].width -= 8.0;
    // The reader parts the name from its bracket, whose ink begins late.
    let after = line[3].text.split_off(9);
    line[3].width = 9.0 * 12.0 - 1.0;
    let left = line[3].left + 9.0 * 12.0 + 4.0;
    line.insert(4, word(&after, left, 0.0, 7.0 * 12.0 - 7.0));
    let more = even("    more words that are even", 30.0, 12.0);
    assert_eq!(
        compose(vec![line, more], true),
        "let next = first.max(count) -> done\n    more words that are even"
    );
}

#[test]
fn other_text_is_not_indented_and_paragraphs_are_parted() {
    let lines = vec![
        uneven("A centred heading", 90.0, 0.0),
        uneven("The first line of it", 0.0, 60.0),
        uneven("and then the second", 0.0, 90.0),
        uneven("and the last one", 0.0, 120.0),
    ];
    assert_eq!(
        compose(lines, true),
        "A centred heading\n\nThe first line of it\nand then the second\nand the last one"
    );
}

#[test]
fn a_paragraph_runs_on_without_breaks() {
    let lines = vec![
        uneven("What wraps is one para-", 0.0, 0.0),
        uneven("graph of plain", 0.0, 30.0),
        uneven("text, well", 0.0, 60.0),
        uneven("Another", 0.0, 120.0),
    ];
    assert_eq!(
        compose(lines, false),
        "What wraps is one paragraph of plain text, well\n\nAnother"
    );
}

#[test]
fn lines_at_one_height_are_a_row_with_a_tab_between_columns() {
    let lines = vec![
        uneven("Name", 0.0, 0.0),
        uneven("Storage used", 0.0, 30.0),
        uneven("Price", 300.0, 2.0),
        uneven("$12", 300.0, 31.0),
    ];
    assert_eq!(compose(lines, true), "Name\tPrice\nStorage used\t$12");
}

#[test]
fn chinese_and_japanese_have_no_spaces_put_in() {
    let line = vec![
        word("设", 0.0, 0.0, 20.0),
        word("置", 22.0, 0.0, 20.0),
        word("Wi-Fi", 48.0, 0.0, 50.0),
    ];
    assert_eq!(compose(vec![line], true), "设置 Wi-Fi");
    assert_eq!(compose(Vec::new(), true), "");
}

#[test]
fn a_drag_either_way_picks_pixels_and_a_click_picks_nothing() {
    let window = (1000.0, 500.0);
    let picture = (1500, 750);
    let area = picked((300.0, 200.0), (100.0, 100.0), window, picture);
    let expected = Area {
        left: 150,
        top: 150,
        width: 300,
        height: 150,
    };
    assert_eq!(area, Some(expected));
    let past = picked((900.0, 400.0), (1200.0, 600.0), window, picture);
    assert_eq!(
        past.map(|a| (a.left + a.width, a.top + a.height)),
        Some(picture)
    );
    assert_eq!(picked((10.0, 10.0), (12.0, 90.0), window, picture), None);
}

#[test]
fn light_letters_on_dark_turn_dark_on_light_and_get_a_margin() {
    let mut bgra = vec![40u8; 10 * 6 * 4];
    let letter = (2 * 10 + 5) * 4;
    bgra[letter..letter + 4].fill(200);
    let whole = Area {
        left: 1,
        top: 1,
        width: 8,
        height: 4,
    };
    let picture = prepare(grey(&bgra, 10, whole));
    assert_eq!((picture.width, picture.height), (8 + 24, 4 + 24));
    let at = |x: u32, y: u32| picture.pixels[((y + MARGIN) * picture.width + x + MARGIN) as usize];
    assert_eq!(at(4, 1), 0, "the letter");
    assert_eq!(at(0, 0), 255, "the ground");
    assert_eq!(picture.pixels[0], 255, "the margin");
    assert_eq!(picture.pixels.len(), 32 * 28);
}

#[test]
fn small_pictures_are_doubled_and_none_outgrows_the_reader() {
    assert_eq!(enlarge(400, 200, 10_000), 2.0);
    assert_eq!(enlarge(3840, 2160, 10_000), 1.0);
    assert_eq!(enlarge(2000, 100, 2600), 1.3);
    assert_eq!(enlarge(5200, 100, 2600), 0.5);
}
