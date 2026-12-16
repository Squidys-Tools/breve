//! Answers fend gives in one unit that people read in several, and the few conversions that
//! aren't a scale: a duration as hours and minutes, a download time, a running pace, a musical
//! note's pitch, decibel-milliwatts, and rounding to the nearest step.

use fend_core::Context;

use super::phrase::{find_phrase, rewrite, split_conversion};
use super::{Worked, engine};

const NOTES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

pub(super) fn work(query: &str, context: &Context) -> Option<Worked> {
    if let Some(rest) = strip_word(query, "transfer") {
        let at = find_phrase(rest, "at", 0)?;
        let seconds = engine::number(&engine::run(
            &format!(
                "(({}) / ({}) / (1 second)) to unitless",
                rewrite(&rest[..at]),
                rewrite(&rest[at + 2..])
            ),
            context,
        )?)?;
        return Some(plain(timespan(seconds)?));
    }
    let (from, to) = split_conversion(query)?;
    let to_lower = to.to_ascii_lowercase();
    match to_lower.as_str() {
        "timespan" | "mixed" | "duration" | "hh:mm" | "hh:mm:ss" => {
            let seconds = engine::number(&engine::run(
                &format!("(({}) / (1 second)) to unitless", rewrite(from)),
                context,
            )?)?;
            return Some(plain(timespan(seconds)?));
        }
        "hz" | "hertz" => {
            return note_pitch(from).map(|hertz| plain(format!("{} Hz", trim(hertz, 2))));
        }
        "note" => {
            let hertz = engine::number(&engine::run(
                &format!("(({}) / (1 Hz)) to unitless", rewrite(from)),
                context,
            )?)?;
            return Some(plain(nearest_note(hertz)?));
        }
        "dbm" => {
            let milliwatts = engine::number(&engine::run(
                &format!("(({}) / (1 mW)) to unitless", rewrite(from)),
                context,
            )?)?;
            return (milliwatts > 0.0)
                .then(|| plain(format!("{} dBm", trim(10.0 * milliwatts.log10(), 4))));
        }
        _ => {}
    }
    if let Some(step) = strip_word(&to_lower, "nearest") {
        let step = match step {
            "whole" | "integer" | "one" | "unit" => "1",
            "ten" => "10",
            "hundred" => "100",
            "thousand" => "1000",
            "tenth" => "0.1",
            "hundredth" => "0.01",
            "thousandth" => "0.001",
            other => other,
        };
        return engine::run(
            &format!("round(({}) / ({step})) * ({step})", rewrite(from)),
            context,
        )
        .map(Worked::of);
    }
    if let Some((first, second)) = to.split_once(" and ") {
        return two_units(from, first.trim(), second.trim(), context);
    }
    if let Some(decibels) = from.to_ascii_lowercase().strip_suffix("dbm") {
        let decibels: f64 = decibels.trim().parse().ok()?;
        let milliwatts = 10f64.powf(decibels / 10.0);
        return engine::run(&format!("{milliwatts} mW to {to}"), context).map(Worked::of);
    }
    pace(from, to, context)
}

fn plain(value: String) -> Worked {
    Worked {
        value,
        approximate: false,
        detail: None,
    }
}

fn strip_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let lower = text.to_ascii_lowercase();
    lower
        .starts_with(word)
        .then(|| text[word.len()..].trim_start())
        .filter(|rest| rest.len() < text.len() - word.len() || word.len() == text.len())
}

/// `100 months in years and months`: whole years, and the rest in months.
fn two_units(from: &str, first: &str, second: &str, context: &Context) -> Option<Worked> {
    let from = rewrite(from);
    let whole = engine::number(&engine::run(
        &format!("floor((({from}) / (1 {first})) to unitless)"),
        context,
    )?)?;
    let head = engine::run(&format!("{whole} {first}"), context)?;
    let rest = engine::run(&format!("({from}) - {whole} {first} to {second}"), context)?;
    Some(Worked {
        value: format!("{} {}", head.text, rest.text),
        approximate: rest.approximate,
        detail: None,
    })
}

/// `13:24 min/mile in mph`, and `8 mph in min/mile` back to a pace in minutes and seconds.
fn pace(from: &str, to: &str, context: &Context) -> Option<Worked> {
    if let Some((clock, unit)) = from.split_once(' ')
        && let Some(per) = unit.trim().strip_prefix("min/")
        && let Some((minutes, seconds)) = clock.split_once(':')
    {
        let minutes = minutes.parse::<f64>().ok()? + seconds.parse::<f64>().ok()? / 60.0;
        return engine::run(&format!("1 / ({minutes} min / {per}) to {to}"), context)
            .map(Worked::of);
    }
    let per = to.strip_prefix("min/")?;
    let minutes = engine::number(&engine::run(
        &format!("((1 / ({})) / (1 min / {per})) to unitless", rewrite(from)),
        context,
    )?)?;
    let seconds = (minutes * 60.0).round() as u64;
    Some(plain(format!(
        "{}:{:02} min/{per}",
        seconds / 60,
        seconds % 60
    )))
}

/// A duration in seconds as `2 hours 25 minutes`.
pub(super) fn timespan(seconds: f64) -> Option<String> {
    if !seconds.is_finite() {
        return None;
    }
    let negative = seconds < 0.0;
    let mut left = (seconds.abs() * 1000.0).round() / 1000.0;
    let mut parts = Vec::new();
    for (size, one, many) in [
        (86_400.0, "day", "days"),
        (3_600.0, "hour", "hours"),
        (60.0, "minute", "minutes"),
    ] {
        let count = (left / size).floor();
        if count >= 1.0 {
            parts.push(format!("{count} {}", if count == 1.0 { one } else { many }));
            left -= count * size;
        }
    }
    if left > 0.0 || parts.is_empty() {
        let unit = if left == 1.0 { "second" } else { "seconds" };
        parts.push(format!("{} {unit}", trim(left, 3)));
    }
    let text = parts.join(" ");
    Some(if negative { format!("-{text}") } else { text })
}

/// The pitch of a note like `A4`, `c#3` or `Bb5` in equal temperament, A4 at 440 Hz.
fn note_pitch(note: &str) -> Option<f64> {
    let mut characters = note.trim().chars();
    let letter = characters.next()?.to_ascii_uppercase();
    let rest: String = characters.collect();
    let (shift, octave) = match rest.chars().next()? {
        '#' | '♯' => (1, &rest[rest.chars().next()?.len_utf8()..]),
        'b' | '♭' if rest.len() > 1 => (-1, &rest[rest.chars().next()?.len_utf8()..]),
        _ => (0, rest.as_str()),
    };
    let octave: i32 = octave.parse().ok()?;
    let index = NOTES
        .iter()
        .position(|name| name.starts_with(letter) && name.len() == 1)? as i32;
    let midi = (octave + 1) * 12 + index + shift;
    Some(440.0 * 2f64.powf(f64::from(midi - 69) / 12.0))
}

/// The note nearest a pitch, and how far off it is in cents.
fn nearest_note(hertz: f64) -> Option<String> {
    if hertz <= 0.0 || !hertz.is_finite() {
        return None;
    }
    let midi = 69.0 + 12.0 * (hertz / 440.0).log2();
    let nearest = midi.round();
    let cents = ((midi - nearest) * 100.0).round() as i32;
    let index = (nearest as i64).rem_euclid(12) as usize;
    let octave = (nearest as i64).div_euclid(12) - 1;
    let name = format!("{}{octave}", NOTES[index]);
    Some(match cents {
        0 => name,
        cents => format!("{name} {cents:+} cents"),
    })
}

/// `number` with at most `places` decimals and no trailing zeros.
fn trim(number: f64, places: usize) -> String {
    let text = format!("{number:.places$}");
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_string(),
        false => text,
    }
}

#[cfg(test)]
mod tests {
    use crate::calc::{Calculator, Options};

    fn shown(query: &str) -> Option<String> {
        Calculator::new(Options::default())
            .answer(query)
            .map(|answer| answer.shown)
    }

    #[test]
    fn durations_read_in_mixed_units() {
        assert_eq!(
            shown("145 mins to timespan").as_deref(),
            Some("2 hours 25 minutes")
        );
        assert_eq!(
            shown("90 seconds to mixed").as_deref(),
            Some("1 minute 30 seconds")
        );
        assert_eq!(
            shown("100 months in years and months").as_deref(),
            Some("8 years 4 months")
        );
        assert_eq!(
            shown("transfer 1 TB at 100 Mbps").as_deref(),
            Some("22 hours 13 minutes 20 seconds")
        );
    }

    #[test]
    fn paces_convert_both_ways() {
        assert_eq!(
            shown("13:24 min/mile in mph").as_deref(),
            Some("4.4776119403 mph")
        );
        assert_eq!(shown("8 mph in min/mile").as_deref(), Some("7:30 min/mile"));
    }

    #[test]
    fn notes_and_pitches() {
        assert_eq!(shown("a4 to hz").as_deref(), Some("440 Hz"));
        assert_eq!(shown("c4 to hz").as_deref(), Some("261.63 Hz"));
        assert_eq!(shown("Bb3 to hz").as_deref(), Some("233.08 Hz"));
        assert_eq!(shown("440 hz to note").as_deref(), Some("A4"));
        assert_eq!(shown("450 hz to note").as_deref(), Some("A4 +39 cents"));
    }

    #[test]
    fn decibel_milliwatts() {
        assert_eq!(shown("30 dBm in watts").as_deref(), Some("1 watt"));
        assert_eq!(shown("1 W to dBm").as_deref(), Some("30 dBm"));
    }

    #[test]
    fn rounding_to_the_nearest_step() {
        assert_eq!(
            shown("3.14159 to nearest hundredth").as_deref(),
            Some("3.14")
        );
        assert_eq!(shown("1234 to nearest hundred").as_deref(), Some("1,200"));
    }
}
