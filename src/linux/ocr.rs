//! Reading the text on a picture with Tesseract, the reader every distribution packages, run as a
//! process of its own on this PC. It reads the languages installed beside it.

use std::io::{ErrorKind, Write};
use std::process::{Command, Stdio};

use model::screen_text::{Grey, Word};

const PROGRAM: &str = "tesseract";
/// What to say when it isn't installed.
const MISSING: &str = "Install tesseract to read text";
/// Each language read makes it slower, and some distributions install every one there is.
const LANGUAGES: usize = 4;
/// Below this confidence, in percent, a word without a letter or digit is a line or an icon.
const DOUBTFUL: f32 = 40.0;

/// The longest side of a picture [`read`] takes, in pixels.
pub fn most() -> u32 {
    i16::MAX as u32
}

/// Whether there is a reader, or what to tell the user.
pub fn check() -> Result<(), String> {
    languages().map(drop)
}

/// The words on `picture`, dark on light, a list for each line of them. Blocking: call it from a
/// worker thread.
pub fn read(picture: &Grey) -> Result<Vec<Vec<Word>>, String> {
    let languages = languages()?;
    let mut child = tesseract()
        // Page segmentation 6: one block of text, whatever its size.
        .args(["stdin", "stdout", "-l", &languages])
        .args(["--psm", "6", "--dpi", "300", "tsv"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| failed(&err))?;
    if let Some(mut stdin) = child.stdin.take() {
        // A failure here is told by how it exits.
        let header = format!("P5\n{} {}\n255\n", picture.width, picture.height);
        (stdin.write_all(header.as_bytes()))
            .and_then(|()| stdin.write_all(&picture.pixels))
            .ok();
    }
    let output = child.wait_with_output().map_err(|err| failed(&err))?;
    if !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr);
        return Err(format!("tesseract failed: {}", why.trim()));
    }
    Ok(words(&String::from_utf8_lossy(&output.stdout)))
}

fn tesseract() -> Command {
    let mut command = Command::new(PROGRAM);
    // Its threads spin waiting for each other: on a busy machine a line can take minutes.
    command.env("OMP_THREAD_LIMIT", "1");
    command
}

fn failed(err: &std::io::Error) -> String {
    match err.kind() {
        ErrorKind::NotFound => MISSING.into(),
        _ => format!("tesseract didn't run: {err}"),
    }
}

/// The languages to read, as Tesseract takes them ("eng+deu").
fn languages() -> Result<String, String> {
    let output = (tesseract()
        .arg("--list-langs")
        .stdin(Stdio::null())
        .output())
    .map_err(|err| failed(&err))?;
    pick(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| "Install a language for tesseract to read".into())
}

/// Out of what `--list-langs` prints, a heading and then a language a line: English first.
fn pick(listed: &str) -> Option<String> {
    let mut languages: Vec<&str> = (listed.lines().skip(1).map(str::trim))
        // Page orientation and equations, which are no languages.
        .filter(|name| !name.is_empty() && !["osd", "equ"].contains(name))
        .collect();
    languages.sort_by_key(|name| *name != "eng");
    languages.truncate(LANGUAGES);
    (!languages.is_empty()).then(|| languages.join("+"))
}

/// The words in Tesseract's table: level, page, block, paragraph, line, word, left, top, width,
/// height, confidence, text.
fn words(table: &str) -> Vec<Vec<Word>> {
    let mut lines: Vec<Vec<Word>> = Vec::new();
    let mut last = None;
    for row in table.lines() {
        let cells: Vec<&str> = row.split('\t').collect();
        let [
            "5",
            page,
            block,
            paragraph,
            line,
            _,
            left,
            top,
            width,
            height,
            sure,
            text,
        ] = cells[..]
        else {
            continue;
        };
        let number = |cell: &str| cell.parse::<f32>().unwrap_or_default();
        let text = text.trim();
        let noise = number(sure) < DOUBTFUL && !text.chars().any(char::is_alphanumeric);
        if text.is_empty() || noise {
            continue;
        }
        let word = Word {
            text: text.into(),
            left: number(left),
            top: number(top),
            width: number(width),
            height: number(height),
        };
        let place = Some((page, block, paragraph, line));
        match lines.last_mut() {
            Some(words) if place == last => words.push(word),
            Some(_) | None => lines.push(vec![word]),
        }
        last = place;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_come_a_list_a_line_without_the_noise() {
        let table = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
            4\t1\t1\t1\t1\t0\t34\t36\t600\t26\t-1\t\n\
            5\t1\t1\t1\t1\t1\t34\t36\t44\t26\t96.2\tpub\n\
            5\t1\t1\t1\t1\t2\t97\t36\t27\t20\t12.5\tfn\n\
            5\t1\t1\t1\t1\t3\t140\t36\t9\t20\t12.5\t|\n\
            5\t1\t1\t1\t2\t1\t34\t66\t11\t24\t88.8\t}\n";
        let lines = words(table);
        let text: Vec<Vec<&str>> = (lines.iter())
            .map(|line| line.iter().map(|word| word.text.as_str()).collect())
            .collect();
        assert_eq!(text, [vec!["pub", "fn"], vec!["}"]]);
        assert_eq!((lines[0][1].left, lines[0][1].height), (97.0, 20.0));
    }

    #[test]
    fn english_is_read_first_and_no_more_than_a_few() {
        let listed = "List of available languages in \"/usr/share\" (7):\n\
            ces\ndeu\neng\nequ\nfra\nosd\nspa\n";
        assert_eq!(pick(listed).as_deref(), Some("eng+ces+deu+fra"));
        assert_eq!(pick("List of available languages (1):\nosd\n"), None);
    }
}
