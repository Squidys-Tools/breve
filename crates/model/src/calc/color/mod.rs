//! Colours, as Raycast reads them: a colour shown in its other formats (`#ff6363`,
//! `rgb(255 99 99 / 50%)`, `hsl(0 100% 69%)`, `tomato at 50%`), converted (`#12F999 as oklch`),
//! adjusted and mixed (`lighten #12F999 by 10%`, `complementary rebeccapurple`,
//! `mix 30% red and blue`), checked for contrast (`contrast #fff on #12F999`) and read
//! (`hue of #12F999 + 180`). Operations nest in parentheses.

mod names;
mod space;

use fend_core::Context;

use super::{Worked, engine};
use names::NAMES;
use space::{Hsl, Rgba, percent, round};

/// A colour answer: the worked text, and the colour to show beside it.
pub(super) fn work(query: &str, context: &Context) -> Option<(Worked, Option<[u8; 4]>)> {
    let query = query.trim().to_ascii_lowercase();
    if let Some(worked) = contrast(&query) {
        return Some((worked, None));
    }
    if let Some(worked) = channel(&query, context) {
        return Some((worked, None));
    }
    let (body, format) = match split_top(&query, &[" as ", " to ", " in "], true) {
        Some((body, format)) if is_format(format) => (body, Some(format)),
        Some(_) | None => (query.as_str(), None),
    };
    let color = expression(body)?;
    let literal_hex = body.starts_with('#');
    let value = match format {
        Some(format) => written(color, format)?,
        None if literal_hex => color.rgb(),
        None => color.hex(),
    };
    let others: Vec<String> = [color.hex(), color.rgb(), color.hsl_text()]
        .into_iter()
        .filter(|text| *text != value)
        .collect();
    let mut detail = others.join(" \u{b7} ");
    if let Some(name) = name_of(color) {
        detail = format!("{name} \u{b7} {detail}");
    }
    let worked = Worked {
        value,
        approximate: false,
        detail: Some(detail),
    };
    Some((worked, Some(color.bytes())))
}

fn is_format(word: &str) -> bool {
    matches!(
        word,
        "hex" | "rgb" | "rgba" | "hsl" | "hsla" | "hsv" | "hsb" | "cmyk" | "oklch" | "name"
    )
}

fn written(color: Rgba, format: &str) -> Option<String> {
    match format {
        "hex" => Some(color.hex()),
        "rgb" | "rgba" => Some(color.rgb()),
        "hsl" | "hsla" => Some(color.hsl_text()),
        "hsv" | "hsb" => Some(color.hsv_text()),
        "cmyk" => Some(color.cmyk_text()),
        "oklch" => Some(color.oklch_text()),
        "name" => name_of(color).map(str::to_string),
        _ => None,
    }
}

/// `contrast #fff on #12f999`: WCAG's ratio, and the levels it passes.
fn contrast(query: &str) -> Option<Worked> {
    let rest = query
        .strip_prefix("contrast between ")
        .or_else(|| query.strip_prefix("contrast of "))
        .or_else(|| query.strip_prefix("contrast "))?;
    let (first, second) = split_top(rest, &[" on ", " and ", " vs ", " against "], false)?;
    let (first, second) = (expression(first)?, expression(second)?);
    let (light, dark) = {
        let (a, b) = (first.luminance(), second.luminance());
        (a.max(b), a.min(b))
    };
    let ratio = (light + 0.05) / (dark + 0.05);
    let level = if ratio >= 7.0 {
        "Passes AA and AAA"
    } else if ratio >= 4.5 {
        "Passes AA, fails AAA"
    } else if ratio >= 3.0 {
        "Passes AA for large text only"
    } else {
        "Fails AA and AAA"
    };
    Some(Worked {
        value: format!("{}:1", round(ratio, 2)),
        approximate: false,
        detail: Some(level.to_string()),
    })
}

/// `hue of #12f999`, `lightness of red`, and arithmetic after it: `hue of #12f999 + 180`.
fn channel(query: &str, context: &Context) -> Option<Worked> {
    let (name, rest) = query.split_once(" of ")?;
    let (color_text, tail) = match rest.find([' ', '+', '-', '*', '/']) {
        Some(at) if !rest.starts_with('(') && !rest[..at].contains('(') => {
            (&rest[..at], &rest[at..])
        }
        _ => (rest, ""),
    };
    let color = expression(color_text)?;
    let hsl = color.hsl();
    let value = match name {
        "hue" => round(hsl.hue, 2),
        "saturation" => format!("{}%", percent(hsl.saturation)),
        "lightness" => format!("{}%", percent(hsl.lightness)),
        "red" => color.bytes()[0].to_string(),
        "green" => color.bytes()[1].to_string(),
        "blue" => color.bytes()[2].to_string(),
        "alpha" | "opacity" => format!("{}%", percent(color.alpha)),
        "luminance" => round(color.luminance(), 4),
        _ => return None,
    };
    if tail.trim().is_empty() {
        return Some(Worked {
            value,
            approximate: false,
            detail: None,
        });
    }
    let mut worked = engine::run(&format!("{value} {tail}"), context).map(Worked::of)?;
    if name == "hue"
        && let Ok(hue) = worked.value.parse::<f64>()
    {
        worked.value = round(hue.rem_euclid(360.0), 2);
    }
    Some(worked)
}

/// A colour, or an operation on one.
fn expression(text: &str) -> Option<Rgba> {
    let text = text.trim();
    if let Some(inner) = text
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        && balanced(inner)
    {
        return expression(inner);
    }
    for (word, sign, part) in [
        ("lighten ", 1.0, Part::Lightness),
        ("darken ", -1.0, Part::Lightness),
        ("saturate ", 1.0, Part::Saturation),
        ("desaturate ", -1.0, Part::Saturation),
    ] {
        if let Some(rest) = text.strip_prefix(word) {
            let (color, amount) = split_top(rest, &[" by "], true)
                .map_or((rest, 10.0), |(color, amount)| {
                    (color, fraction(amount).unwrap_or(10.0) * 100.0)
                });
            return Some(adjust(expression(color)?, part, sign * amount / 100.0));
        }
    }
    if let Some(rest) = text.strip_prefix("invert ") {
        let color = expression(rest)?;
        return Some(Rgba {
            red: 1.0 - color.red,
            green: 1.0 - color.green,
            blue: 1.0 - color.blue,
            ..color
        });
    }
    if let Some(rest) = text
        .strip_prefix("complementary ")
        .or_else(|| text.strip_prefix("complement of "))
        .or_else(|| text.strip_prefix("complement "))
    {
        let color = expression(rest)?;
        let hsl = color.hsl();
        return Some(Rgba::from_hsl(
            Hsl {
                hue: hsl.hue + 180.0,
                ..hsl
            },
            color.alpha,
        ));
    }
    if let Some(rest) = text
        .strip_prefix("grayscale ")
        .or_else(|| text.strip_prefix("greyscale "))
    {
        let color = expression(rest)?;
        return Some(Rgba::from_hsl(
            Hsl {
                saturation: 0.0,
                ..color.hsl()
            },
            color.alpha,
        ));
    }
    if let Some(rest) = text.strip_prefix("mix ") {
        let (weight, rest) = match rest.split_once(' ') {
            Some((weight, rest)) if weight.ends_with('%') => (fraction(weight)?, rest),
            _ => (0.5, rest),
        };
        let (first, second) = split_top(rest, &[" and ", " with "], false)?;
        let (first, second) = (expression(first)?, expression(second)?);
        let blend = |a: f64, b: f64| a * weight + b * (1.0 - weight);
        return Some(Rgba {
            red: blend(first.red, second.red),
            green: blend(first.green, second.green),
            blue: blend(first.blue, second.blue),
            alpha: blend(first.alpha, second.alpha),
        });
    }
    if let Some((color, alpha)) = split_top(text, &[" at "], true) {
        return Some(Rgba {
            alpha: fraction(alpha)?,
            ..expression(color)?
        });
    }
    literal(text)
}

#[derive(Clone, Copy)]
enum Part {
    Lightness,
    Saturation,
}

fn adjust(color: Rgba, part: Part, by: f64) -> Rgba {
    let hsl = color.hsl();
    let hsl = match part {
        Part::Lightness => Hsl {
            lightness: (hsl.lightness + by).clamp(0.0, 1.0),
            ..hsl
        },
        Part::Saturation => Hsl {
            saturation: (hsl.saturation + by).clamp(0.0, 1.0),
            ..hsl
        },
    };
    Rgba::from_hsl(hsl, color.alpha)
}

/// `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`, `hsla()` or a CSS name.
fn literal(text: &str) -> Option<Rgba> {
    if let Some(hex) = text.strip_prefix('#') {
        return from_hex(hex);
    }
    if let Some((_, hex)) = NAMES.iter().find(|(name, _)| *name == text) {
        return Some(Rgba::from_hex(*hex, 1.0));
    }
    let (function, arguments) = text.strip_suffix(')')?.split_once('(')?;
    let (channels, alpha) = match arguments.split_once('/') {
        Some((channels, alpha)) => (channels, Some(alpha)),
        None => (arguments, None),
    };
    let mut values: Vec<&str> = channels
        .split([',', ' '])
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect();
    let alpha = match (alpha, values.len()) {
        (Some(alpha), 3) => fraction(alpha)?,
        (None, 4) => fraction(values.pop()?)?,
        (None, 3) => 1.0,
        _ => return None,
    };
    match function.trim() {
        "rgb" | "rgba" => {
            let channel = |value: &str| match value.strip_suffix('%') {
                Some(percentage) => percentage.parse::<f64>().ok().map(|number| number / 100.0),
                None => value.parse::<f64>().ok().map(|number| number / 255.0),
            };
            Some(Rgba {
                red: channel(values[0])?,
                green: channel(values[1])?,
                blue: channel(values[2])?,
                alpha,
            })
        }
        "hsl" | "hsla" => {
            let hue: f64 = values[0].trim_end_matches("deg").parse().ok()?;
            let part = |value: &str| {
                value
                    .trim_end_matches('%')
                    .parse::<f64>()
                    .ok()
                    .map(|number| number / 100.0)
            };
            Some(Rgba::from_hsl(
                Hsl {
                    hue,
                    saturation: part(values[1])?,
                    lightness: part(values[2])?,
                },
                alpha,
            ))
        }
        _ => None,
    }
}

fn from_hex(hex: &str) -> Option<Rgba> {
    if !hex.chars().all(|character| character.is_ascii_hexdigit()) {
        return None;
    }
    let doubled: String = match hex.len() {
        3 | 4 => hex
            .chars()
            .flat_map(|character| [character, character])
            .collect(),
        6 | 8 => hex.to_string(),
        _ => return None,
    };
    let value = u32::from_str_radix(&doubled, 16).ok()?;
    match doubled.len() {
        8 => Some(Rgba::from_hex(value >> 8, f64::from(value & 0xff) / 255.0)),
        _ => Some(Rgba::from_hex(value, 1.0)),
    }
}

/// `50%` or `0.5` as 0.5.
fn fraction(text: &str) -> Option<f64> {
    let text = text.trim();
    let value = match text.strip_suffix('%') {
        Some(percentage) => percentage.trim().parse::<f64>().ok()? / 100.0,
        None => text.parse::<f64>().ok()?,
    };
    Some(value.clamp(0.0, 1.0))
}

/// The CSS name of exactly this colour, where it has one.
fn name_of(color: Rgba) -> Option<&'static str> {
    if color.alpha < 1.0 {
        return None;
    }
    let [red, green, blue, _] = color.bytes();
    let hex = (u32::from(red) << 16) | (u32::from(green) << 8) | u32::from(blue);
    NAMES
        .iter()
        .find(|(_, value)| *value == hex)
        .map(|(name, _)| *name)
}

/// `text` split at the first (or with `last`, the last) of `words` outside parentheses.
fn split_top<'a>(text: &'a str, words: &[&str], last: bool) -> Option<(&'a str, &'a str)> {
    let mut found: Option<(usize, usize)> = None;
    let mut depth = 0i32;
    for (at, character) in text.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 => {
                if let Some(word) = words.iter().find(|word| text[at..].starts_with(**word)) {
                    if !last {
                        return Some((&text[..at], &text[at + word.len()..]));
                    }
                    found = Some((at, word.len()));
                }
            }
            _ => {}
        }
    }
    let (at, length) = found?;
    Some((&text[..at], &text[at + length..]))
}

fn balanced(text: &str) -> bool {
    let mut depth = 0i32;
    for character in text.chars() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
    }
    depth == 0
}

#[cfg(test)]
mod tests {
    use crate::calc::{Calculator, Options};

    fn answer(query: &str) -> Option<(String, Option<String>, Option<[u8; 4]>)> {
        Calculator::new(Options::default())
            .answer(query)
            .map(|answer| (answer.shown, answer.detail, answer.color))
    }

    fn shown(query: &str) -> Option<String> {
        answer(query).map(|(shown, ..)| shown)
    }

    #[test]
    fn a_colour_is_shown_in_its_other_formats() {
        assert_eq!(
            answer("#ff6363"),
            Some((
                "rgb(255, 99, 99)".into(),
                Some("#ff6363 \u{b7} hsl(0 100% 69.4%)".into()),
                Some([255, 99, 99, 255])
            ))
        );
        assert_eq!(shown("rgb(255, 99, 99)").as_deref(), Some("#ff6363"));
        assert_eq!(shown("rgb(255 99 99 / 50%)").as_deref(), Some("#ff636380"));
        assert_eq!(shown("hsl(0 100% 69%)").as_deref(), Some("#ff6161"));
        assert_eq!(
            answer("red").map(|(shown, detail, _)| (shown, detail)),
            Some((
                "#ff0000".into(),
                Some("red \u{b7} rgb(255, 0, 0) \u{b7} hsl(0 100% 50%)".into())
            ))
        );
        assert_eq!(shown("tomato at 50%").as_deref(), Some("#ff634780"));
    }

    #[test]
    fn colours_convert() {
        assert_eq!(
            shown("#12F999 as rgb").as_deref(),
            Some("rgb(18, 249, 153)")
        );
        assert_eq!(
            shown("#12F999 as oklch").as_deref(),
            Some("oklch(86.48% 0.2053 156.62)")
        );
        assert_eq!(
            shown("#12F999 as cmyk").as_deref(),
            Some("cmyk(92.8% 0% 38.6% 2.4%)")
        );
        assert_eq!(shown("#663399 as name").as_deref(), Some("rebeccapurple"));
    }

    #[test]
    fn colours_adjust_and_mix() {
        assert_eq!(shown("lighten #12F999 by 10%").as_deref(), Some("#44faae"));
        assert_eq!(shown("invert #12F999").as_deref(), Some("#ed0666"));
        assert_eq!(
            shown("complementary rebeccapurple").as_deref(),
            Some("#669933")
        );
        assert_eq!(shown("mix red and blue").as_deref(), Some("#800080"));
        assert_eq!(shown("mix 30% red and blue").as_deref(), Some("#4d00b3"));
        assert_eq!(
            shown("lighten (complementary #12F999) by 10%").as_deref(),
            Some("#fa4490")
        );
    }

    #[test]
    fn contrast_and_channels() {
        assert_eq!(
            answer("contrast #fff on #12F999").map(|(shown, detail, _)| (shown, detail)),
            Some(("1.4:1".into(), Some("Fails AA and AAA".into())))
        );
        assert_eq!(shown("contrast black on white").as_deref(), Some("21:1"));
        assert_eq!(shown("hue of #12F999").as_deref(), Some("155.06"));
        assert_eq!(shown("hue of #12F999 + 180").as_deref(), Some("335.06"));
    }

    #[test]
    fn what_is_no_colour_has_no_colour_answer() {
        for query in ["redis", "#zzz", "Chrome"] {
            assert_eq!(answer(query).and_then(|(.., color)| color), None, "{query}");
        }
    }
}
