//! What Coffee asks of the page it thinks it is in, by the names `prepare.sh` gives them on Linux.

use std::slice;
use std::time::Duration;

use unicode_segmentation::UnicodeSegmentation;

use crate::desk;
use crate::editor::{Editor, Holds};
use crate::paint::Painter;

/// # Safety
/// `length` bytes of UTF-8 start at `start` and stay while the text is used, as Coffee promises for every call here.
unsafe fn text<'a>(start: *const u8, length: usize) -> &'a str {
    if length == 0 {
        return "";
    }
    // SAFETY: as above.
    unsafe { str::from_utf8_unchecked(slice::from_raw_parts(start, length)) }
}

#[unsafe(no_mangle)]
extern "C" fn coffee_host_now() -> f64 {
    desk::with(|desk| desk.now())
}

#[unsafe(no_mangle)]
extern "C" fn coffee_host_request_frame() {
    desk::with(|desk| desk.wants_frame = true);
}

#[unsafe(no_mangle)]
extern "C" fn coffee_host_schedule(token: u32, after: f64) {
    let after = Duration::try_from_secs_f64(after / 1000.0).unwrap_or_default();
    desk::with(|desk| desk.schedule(token, after));
}

#[unsafe(no_mangle)]
extern "C" fn coffee_host_cancel(token: u32) {
    desk::with(|desk| desk.timers.remove(&token));
}

#[unsafe(no_mangle)]
unsafe extern "C" fn coffee_host_cursor(name: *const u8, length: usize) {
    // SAFETY: Coffee's own string, for this call.
    let name = unsafe { text(name, length) };
    desk::with(|desk| name.clone_into(&mut desk.cursor));
}

/// What hangs from the screen's edge has no title to show.
#[unsafe(no_mangle)]
extern "C" fn coffee_host_title(_title: *const u8, _length: usize) {}

#[unsafe(no_mangle)]
unsafe extern "C" fn coffee_host_report(line: *const u8, length: usize) {
    // SAFETY: Coffee's own string, for this call.
    eprintln!("breve: {}", unsafe { text(line, length) });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn coffee_host_present(records: *const f32, count: usize, scale: f32) {
    let records = match count {
        0 => &[],
        // SAFETY: Coffee's own table of `count` numbers, for this call.
        _ => unsafe { slice::from_raw_parts(records, count) },
    };
    desk::with(|desk| {
        if let Some(painter) = &mut desk.painter {
            painter.paint(records, scale, &desk.letters, &desk.pictures);
        }
    });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn coffee_host_measure(
    words: *const u8,
    length: usize,
    font: *const u8,
    font_length: usize,
    tracking: f32,
    out: *mut f32,
) {
    // SAFETY: Coffee's own strings, for this call.
    let (words, font) = unsafe { (text(words, length), text(font, font_length)) };
    let size = desk::with(|desk| desk.letters.measure(words, font, tracking));
    // SAFETY: room for four numbers, for this call.
    unsafe { out.cast::<[f32; 4]>().write_unaligned(size) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn coffee_host_run(
    words: *const u8,
    length: usize,
    font: *const u8,
    font_length: usize,
    tracking: f32,
    scale: f32,
) -> u32 {
    // SAFETY: Coffee's own strings, for this call.
    let (words, font) = unsafe { (text(words, length), text(font, font_length)) };
    desk::with(|desk| {
        let gl = desk.painter.as_ref().map(Painter::gl);
        desk.letters.set(words, font, tracking, scale, gl)
    })
}

#[unsafe(no_mangle)]
extern "C" fn coffee_host_drop_run(id: u32) {
    desk::with(|desk| desk.letters.drop_run(id));
}

/// Pictures come as pixels. breve gives Coffee no file or address to read one from.
#[unsafe(no_mangle)]
unsafe extern "C" fn coffee_host_image(
    id: u32,
    kind: u32,
    width: u32,
    height: u32,
    pixels: *const u8,
    length: usize,
) {
    if kind != 0 || length != (width * height * 4) as usize || length == 0 {
        eprintln!("breve: a picture came in a form this window cannot show ({kind})");
        return;
    }
    // SAFETY: Coffee's own pixels, for this call.
    let pixels = unsafe { slice::from_raw_parts(pixels, length) };
    desk::with(|desk| {
        if let Some(painter) = &desk.painter {
            desk.pictures
                .keep(painter.gl(), id, (width, height), pixels);
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn coffee_host_drop_image(id: u32) {
    desk::with(|desk| desk.pictures.drop(id));
}

/// The field with the keyboard has changed, or (`enabled` 0) none has it. Where it is on the screen and how it looks are
/// for a browser's own field, which lies over it.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn coffee_host_edit(
    enabled: u32,
    lines: u32,
    words: *const u8,
    length: usize,
    start: u32,
    end: u32,
    _x: f32,
    _y: f32,
    _width: f32,
    _height: f32,
    _font: *const u8,
    _font_length: usize,
    _color: u32,
    backward: u32,
) {
    if enabled == 0 {
        desk::with(|desk| desk.editor = None);
        return;
    }
    let holds = Holds {
        // SAFETY: Coffee's own string, for this call.
        text: unsafe { text(words, length) }.to_owned(),
        start,
        end,
        backward: backward != 0 && start != end,
    };
    desk::with(|desk| match &mut desk.editor {
        Some(editor) => editor.follow(&holds, lines != 0),
        None => desk.editor = Some(Editor::new(&holds, lines != 0)),
    });
}

/// What a screen reader would be told.
#[unsafe(no_mangle)]
extern "C" fn coffee_host_semantics(_json: *const u8, _length: usize) {}

#[unsafe(no_mangle)]
extern "C" fn coffee_host_clipboard(_words: *const u8, _length: usize) {}

/// The boundary before or after `offset`, both in UTF-16: of a letter (modes 0 and 1) or a word (2 and 3).
#[unsafe(no_mangle)]
unsafe extern "C" fn coffee_host_segment(
    words: *const u8,
    length: usize,
    offset: u32,
    mode: u32,
) -> u32 {
    // SAFETY: Coffee's own string, for this call.
    let words = unsafe { text(words, length) };
    let (forward, by_word) = (mode & 1 == 1, mode >= 2);
    let mut at = 0;
    let mut pieces: Vec<(u32, u32, bool)> = Vec::new();
    let mut add = |piece: &str| {
        let end = at + piece.encode_utf16().count() as u32;
        pieces.push((at, end, piece.chars().any(char::is_alphanumeric)));
        at = end;
    };
    match by_word {
        true => words.split_word_bounds().for_each(&mut add),
        false => words.graphemes(true).for_each(&mut add),
    }
    let counts = |(_, _, is_word): &&(u32, u32, bool)| !by_word || *is_word;
    match forward {
        true => pieces
            .iter()
            .filter(counts)
            .find(|piece| piece.1 > offset)
            .map_or(at, |piece| piece.1),
        false => pieces
            .iter()
            .rev()
            .filter(counts)
            .find(|piece| piece.0 < offset)
            .map_or(0, |piece| piece.0),
    }
}
