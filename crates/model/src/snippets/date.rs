//! A placeholder's date: moved by an offset (`+3d -2h`) and written out in a Unicode date
//! pattern (`yyyy-MM-dd`), as Raycast's are. Month and day names are English.

use jiff::{Span, ToSpan, Zoned};

/// `now` moved by each offset in `offsets`: a sign, a number and `m`, `h`, `d`, `M` or `y`.
/// None if one can't be read.
pub fn shifted(now: &Zoned, offsets: &str) -> Option<Zoned> {
    offsets.split_whitespace().try_fold(now.clone(), |at, one| {
        let unit = one.chars().next_back()?;
        let number: i64 = one[..one.len() - unit.len_utf8()].parse().ok()?;
        at.checked_add(span(number, unit)?).ok()
    })
}

fn span(number: i64, unit: char) -> Option<Span> {
    let none = 0.days();
    match unit {
        'm' => none.try_minutes(number),
        'h' => none.try_hours(number),
        'd' => none.try_days(number),
        'w' => none.try_weeks(number),
        'M' => none.try_months(number),
        'y' => none.try_years(number),
        _ => return None,
    }
    .ok()
}

/// Write `at` in `pattern`: runs of a letter are fields, text in single quotes and anything that
/// is no letter is itself, and so is a letter that names no field.
pub fn format(at: &Zoned, pattern: &str) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(first) = rest.chars().next() {
        if let Some(quoted) = rest.strip_prefix('\'') {
            if let Some(after) = quoted.strip_prefix('\'') {
                out.push('\'');
                rest = after;
                continue;
            }
            let (text, after) = quoted.split_once('\'').unwrap_or((quoted, ""));
            out.push_str(text);
            rest = after;
            continue;
        }
        let end = rest.find(|c| c != first).unwrap_or(rest.len());
        let (run, after) = rest.split_at(end);
        match first
            .is_ascii_alphabetic()
            .then(|| field(at, first, run.len()))
        {
            Some(Some(value)) => out.push_str(&value),
            Some(None) | None => out.push_str(run),
        }
        rest = after;
    }
    out
}

fn field(at: &Zoned, letter: char, count: usize) -> Option<String> {
    let padded = |value: i64| format!("{value:0count$}");
    let named = |name: &str| match count {
        ..=3 => name.chars().take(3).collect(),
        4 => name.to_owned(),
        _ => name.chars().take(1).collect(),
    };
    let hour = i64::from(at.hour());
    let twelve = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    Some(match letter {
        'y' | 'Y' if count == 2 => format!("{:02}", at.year().rem_euclid(100)),
        'y' | 'Y' => padded(i64::from(at.year())),
        'Q' | 'q' => {
            let quarter = (i64::from(at.month()) + 2) / 3;
            match count {
                3 => format!("Q{quarter}"),
                _ => padded(quarter),
            }
        }
        'M' | 'L' if count > 2 => named(&at.strftime("%B").to_string()),
        'M' | 'L' => padded(i64::from(at.month())),
        'w' => padded(i64::from(at.date().iso_week_date().week())),
        'd' => padded(i64::from(at.day())),
        'D' => padded(i64::from(at.day_of_year())),
        'E' | 'c' => named(&at.strftime("%A").to_string()),
        'a' => if hour < 12 { "AM" } else { "PM" }.to_owned(),
        'H' => padded(hour),
        'h' => padded(twelve),
        'm' => padded(i64::from(at.minute())),
        's' => padded(i64::from(at.second())),
        'S' => format!("{:09}", at.subsec_nanosecond())
            .chars()
            .take(count)
            .collect(),
        'z' => at.strftime("%Z").to_string(),
        'Z' | 'X' | 'x' => {
            let minutes = at.offset().seconds() / 60;
            let sign = if minutes < 0 { '-' } else { '+' };
            let (hours, minutes) = (minutes.abs() / 60, minutes.abs() % 60);
            match (letter, count) {
                ('X', _) if hours == 0 && minutes == 0 => "Z".to_owned(),
                ('Z', ..=3) | (_, 2) => format!("{sign}{hours:02}{minutes:02}"),
                _ => format!("{sign}{hours:02}:{minutes:02}"),
            }
        }
        _ => return None,
    })
}
