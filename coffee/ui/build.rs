//! Turns breve's SVG icons into Rust: each is a few stroked or filled outlines on a 24 by 24 grid, which
//! Coffee can draw at any size on any platform, with no SVG reader in the app.

use std::error::Error;
use std::fmt::Write as _;
use std::path::Path;
use std::{env, fs};

type Point = (f64, f64);

fn main() -> Result<(), Box<dyn Error>> {
    let icons = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("../../assets/icons");
    println!("cargo::rerun-if-changed={}", icons.display());
    println!("cargo::rerun-if-changed=build.rs");
    let mut files: Vec<_> = fs::read_dir(&icons)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "svg"))
        .collect();
    files.sort();
    let (mut names, mut arms) = (String::new(), String::new());
    for file in files {
        let stem = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or("an icon without a name")?;
        let svg = fs::read_to_string(&file)?;
        let name: String = stem.split('-').map(capital).collect();
        let stroked = svg.contains("stroke=\"currentColor\"");
        let outline = outline(&svg).map_err(|err| format!("{stem}.svg: {err}"))?;
        writeln!(names, "    {name},")?;
        writeln!(arms, "        Icon::{name} => ({stroked}, &[{outline}]),")?;
    }
    let code = format!(
        "#[derive(Clone, Copy, PartialEq, Eq, Debug)]\npub enum Icon {{\n{names}}}\n\n\
         fn outline(icon: Icon) -> (bool, &'static [Segment]) {{\n    match icon {{\n{arms}    }}\n}}\n"
    );
    fs::write(Path::new(&env::var("OUT_DIR")?).join("icons.rs"), code)?;
    Ok(())
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// Every shape of `svg` as one list of segments.
fn outline(svg: &str) -> Result<String, Box<dyn Error>> {
    let mut out = String::new();
    for tag in svg.split('<').skip(2) {
        let number = |name: &str| attribute(tag, name).and_then(|value| value.parse::<f64>().ok());
        if tag.starts_with("path") {
            path(attribute(tag, "d").ok_or("a path without a d")?, &mut out)?;
        } else if tag.starts_with("circle") {
            let (x, y) = (number("cx").ok_or("cx")?, number("cy").ok_or("cy")?);
            ellipse((x, y), number("r").ok_or("r")?, &mut out);
        } else if tag.starts_with("rect") {
            let at = (number("x").unwrap_or(0.0), number("y").unwrap_or(0.0));
            let size = (
                number("width").ok_or("width")?,
                number("height").ok_or("height")?,
            );
            rect(at, size, number("rx").unwrap_or(0.0), &mut out);
        }
    }
    Ok(out)
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[start..].split('"').next()
}

fn emit(out: &mut String, kind: &str, points: &[Point]) {
    out.push_str(kind);
    if !points.is_empty() {
        let list: Vec<_> = points
            .iter()
            .map(|(x, y)| format!("{x:.4}, {y:.4}"))
            .collect();
        out.push_str(&format!("([{}])", list.join(", ")));
    }
    out.push_str(", ");
}

/// How far a quarter circle's handles reach, as a share of its radius.
const QUARTER: f64 = 0.552_284_75;

fn ellipse((x, y): Point, r: f64, out: &mut String) {
    rect((x - r, y - r), (2.0 * r, 2.0 * r), r, out);
}

fn rect((x, y): Point, (w, h): Point, r: f64, out: &mut String) {
    let (right, bottom, k) = (x + w, y + h, r * (1.0 - QUARTER));
    emit(out, "Move", &[(x + r, y)]);
    emit(out, "Line", &[(right - r, y)]);
    emit(
        out,
        "Curve",
        &[(right - k, y), (right, y + k), (right, y + r)],
    );
    emit(out, "Line", &[(right, bottom - r)]);
    emit(
        out,
        "Curve",
        &[
            (right, bottom - k),
            (right - k, bottom),
            (right - r, bottom),
        ],
    );
    emit(out, "Line", &[(x + r, bottom)]);
    emit(
        out,
        "Curve",
        &[(x + k, bottom), (x, bottom - k), (x, bottom - r)],
    );
    emit(out, "Line", &[(x, y + r)]);
    emit(out, "Curve", &[(x, y + k), (x + k, y), (x + r, y)]);
    emit(out, "Close", &[]);
}

/// Reads the numbers of a path's data, which may run together ("A.9.9 0 0113 3").
struct Numbers<'a> {
    text: &'a [u8],
    at: usize,
}

impl Numbers<'_> {
    fn skip(&mut self) {
        while self.at < self.text.len()
            && (self.text[self.at] == b',' || self.text[self.at].is_ascii_whitespace())
        {
            self.at += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let byte = *self.text.get(self.at)?;
        byte.is_ascii_alphabetic().then(|| {
            self.at += 1;
            byte
        })
    }

    fn flag(&mut self) -> Result<bool, Box<dyn Error>> {
        self.skip();
        let byte = *self.text.get(self.at).ok_or("a flag is missing")?;
        self.at += 1;
        Ok(byte == b'1')
    }

    fn number(&mut self) -> Result<f64, Box<dyn Error>> {
        self.skip();
        let start = self.at;
        let mut dotted = false;
        while let Some(byte) = self.text.get(self.at) {
            match byte {
                b'-' | b'+' if self.at == start => {}
                b'.' if !dotted => dotted = true,
                b'0'..=b'9' => {}
                _ => break,
            }
            self.at += 1;
        }
        Ok(std::str::from_utf8(&self.text[start..self.at])?.parse()?)
    }

    fn done(&mut self) -> bool {
        self.skip();
        self.at >= self.text.len()
    }
}

fn path(data: &str, out: &mut String) -> Result<(), Box<dyn Error>> {
    let mut numbers = Numbers {
        text: data.as_bytes(),
        at: 0,
    };
    let (mut pen, mut start): (Point, Point) = ((0.0, 0.0), (0.0, 0.0));
    let mut command = b'M';
    while !numbers.done() {
        if let Some(next) = numbers.command() {
            command = next;
        }
        let relative = command.is_ascii_lowercase();
        let from = if relative { pen } else { (0.0, 0.0) };
        let point = |numbers: &mut Numbers| -> Result<Point, Box<dyn Error>> {
            Ok((numbers.number()? + from.0, numbers.number()? + from.1))
        };
        match command.to_ascii_uppercase() {
            b'M' => {
                pen = point(&mut numbers)?;
                start = pen;
                emit(out, "Move", &[pen]);
                // More points after the first are lines.
                command = if relative { b'l' } else { b'L' };
            }
            b'L' => {
                pen = point(&mut numbers)?;
                emit(out, "Line", &[pen]);
            }
            b'H' => {
                pen.0 = numbers.number()? + from.0;
                emit(out, "Line", &[pen]);
            }
            b'V' => {
                pen.1 = numbers.number()? + from.1;
                emit(out, "Line", &[pen]);
            }
            b'Q' => {
                let (handle, to) = (point(&mut numbers)?, point(&mut numbers)?);
                let toward = |p: Point| {
                    (
                        p.0 + (handle.0 - p.0) * 2.0 / 3.0,
                        p.1 + (handle.1 - p.1) * 2.0 / 3.0,
                    )
                };
                emit(out, "Curve", &[toward(pen), toward(to), to]);
                pen = to;
            }
            b'C' => {
                let (a, b, to) = (
                    point(&mut numbers)?,
                    point(&mut numbers)?,
                    point(&mut numbers)?,
                );
                emit(out, "Curve", &[a, b, to]);
                pen = to;
            }
            b'A' => {
                let radii = (numbers.number()?, numbers.number()?);
                let turned = numbers.number()?;
                let (large, sweep) = (numbers.flag()?, numbers.flag()?);
                let to = point(&mut numbers)?;
                if turned != 0.0 && radii.0 != radii.1 {
                    return Err("a turned ellipse".into());
                }
                arc(pen, radii, large, sweep, to, out);
                pen = to;
            }
            b'Z' => {
                emit(out, "Close", &[]);
                pen = start;
            }
            other => return Err(format!("the command {}", other as char).into()),
        }
    }
    Ok(())
}

/// SVG's arc from `from` to `to`, as curves of at most a quarter turn (SVG 1.1, F.6.5).
fn arc(from: Point, radii: Point, large: bool, sweep: bool, to: Point, out: &mut String) {
    let half = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    let short = (half.0 / rx).powi(2) + (half.1 / ry).powi(2);
    if short > 1.0 {
        (rx, ry) = (rx * short.sqrt(), ry * short.sqrt());
    }
    let below = (rx * half.1).powi(2) + (ry * half.0).powi(2);
    let reach = (((rx * ry).powi(2) - below) / below).max(0.0).sqrt()
        * if large == sweep { -1.0 } else { 1.0 };
    let off = (reach * rx * half.1 / ry, -reach * ry * half.0 / rx);
    let centre = (off.0 + (from.0 + to.0) / 2.0, off.1 + (from.1 + to.1) / 2.0);
    let angle = |p: Point| ((p.1 - centre.1) / ry).atan2((p.0 - centre.0) / rx);
    let (first, last) = (angle(from), angle(to));
    let full = std::f64::consts::TAU;
    let mut turn = (last - first) % full;
    if sweep && turn < 0.0 {
        turn += full;
    } else if !sweep && turn > 0.0 {
        turn -= full;
    }
    let pieces = (turn.abs() / (full / 4.0) - 1e-6).ceil().max(1.0);
    let step = turn / pieces;
    let handle = 4.0 / 3.0 * (step / 4.0).tan();
    for piece in 0..pieces as usize {
        let (a, b) = (
            first + step * piece as f64,
            first + step * (piece + 1) as f64,
        );
        let on = |x: f64, y: f64| (centre.0 + rx * x, centre.1 + ry * y);
        emit(
            out,
            "Curve",
            &[
                on(a.cos() - handle * a.sin(), a.sin() + handle * a.cos()),
                on(b.cos() + handle * b.sin(), b.sin() - handle * b.cos()),
                on(b.cos(), b.sin()),
            ],
        );
    }
}
