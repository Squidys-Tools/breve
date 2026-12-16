//! The pieces of a date query: a time of day (`5pm`, `17:30`, `noon`), a day (`31 Mar`,
//! `monday`, `tomorrow`, `2026-03-15`) and a span (`3 weeks`, `2h 30m`). Text comes in folded:
//! lower case, accents off.

use jiff::Span;
use jiff::civil::{Date, Time, Weekday};

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

const WEEKDAYS: [(&str, Weekday); 7] = [
    ("monday", Weekday::Monday),
    ("tuesday", Weekday::Tuesday),
    ("wednesday", Weekday::Wednesday),
    ("thursday", Weekday::Thursday),
    ("friday", Weekday::Friday),
    ("saturday", Weekday::Saturday),
    ("sunday", Weekday::Sunday),
];

/// A time of day: needs `am`/`pm` or a colon, so a bare `5` is no time.
pub(crate) fn clock(text: &str) -> Option<Time> {
    let text = text.trim().replace("a.m.", "am").replace("p.m.", "pm");
    match text.as_str() {
        "noon" | "midday" => return Time::new(12, 0, 0, 0).ok(),
        "midnight" => return Time::new(0, 0, 0, 0).ok(),
        _ => {}
    }
    let (digits, meridiem) = if let Some(rest) = text.strip_suffix("am") {
        (rest.trim(), Some(false))
    } else if let Some(rest) = text.strip_suffix("pm") {
        (rest.trim(), Some(true))
    } else {
        (text.as_str(), None)
    };
    let mut parts = digits.split(':');
    let hour: i8 = parts.next()?.parse().ok()?;
    let minute: i8 = parts.next().map_or(Some(0), |part| part.parse().ok())?;
    let second: i8 = parts.next().map_or(Some(0), |part| part.parse().ok())?;
    if parts.next().is_some() || (meridiem.is_none() && !digits.contains(':')) {
        return None;
    }
    let hour = match meridiem {
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(false) => hour % 12,
        Some(true) => hour % 12 + 12,
        None => hour,
    };
    Time::new(hour, minute, second, 0).ok()
}

/// A day, relative to `today`. A weekday or month alone is the next one when `future`, the last
/// one otherwise; a day of a month without a year is the next one.
pub(crate) fn day(text: &str, today: Date, future: bool) -> Option<Date> {
    let text = text.trim();
    match text {
        "today" => return Some(today),
        "tomorrow" => return today.tomorrow().ok(),
        "yesterday" => return today.yesterday().ok(),
        _ => {}
    }
    if let Some(date) = iso(text) {
        return Some(date);
    }
    let (direction, rest) = if let Some(rest) = text.strip_prefix("next ") {
        (Some(true), rest)
    } else if let Some(rest) = text.strip_prefix("last ") {
        (Some(false), rest)
    } else if let Some(rest) = text.strip_prefix("this ") {
        (None, rest)
    } else {
        (None, text)
    };
    if let Some(weekday) = weekday(rest) {
        let forward = direction.unwrap_or(future);
        return match forward {
            true => today.nth_weekday(1, weekday).ok(),
            false => today.nth_weekday(-1, weekday).ok(),
        };
    }
    if let Some(month) = month(rest) {
        let forward = direction.unwrap_or(future);
        let this_year = Date::new(today.year(), month, 1).ok()?;
        return match (forward, this_year > today, this_year <= today) {
            (true, true, _) | (false, _, true) => Some(this_year),
            (true, false, _) => Date::new(today.year() + 1, month, 1).ok(),
            (false, _, false) => Date::new(today.year() - 1, month, 1).ok(),
        };
    }
    day_of_month(text, today)
}

/// `31 mar`, `march 31st`, `5 august 2027`, `aug 5, 2027`.
fn day_of_month(text: &str, today: Date) -> Option<Date> {
    let words: Vec<&str> = text
        .split(|character: char| character.is_whitespace() || character == ',')
        .filter(|word| !word.is_empty())
        .collect();
    let (month_word, day_word, year_word) = match words.as_slice() {
        [first, second] if month(first).is_some() => (*first, *second, None),
        [first, second] => (*second, *first, None),
        [first, second, third] if month(first).is_some() => (*first, *second, Some(*third)),
        [first, second, third] => (*second, *first, Some(*third)),
        _ => return None,
    };
    let month = month(month_word)?;
    let day: i8 = day_word
        .trim_end_matches(|character: char| character.is_ascii_alphabetic())
        .parse()
        .ok()?;
    match year_word {
        Some(year) => Date::new(year.parse().ok()?, month, day).ok(),
        None => {
            let this_year = Date::new(today.year(), month, day).ok()?;
            match this_year >= today {
                true => Some(this_year),
                false => Date::new(today.year() + 1, month, day).ok(),
            }
        }
    }
}

fn iso(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let year: i16 = parts.next()?.parse().ok()?;
    let month: i8 = parts.next()?.parse().ok()?;
    let day: i8 = parts.next()?.parse().ok()?;
    (parts.next().is_none() && year > 999)
        .then(|| Date::new(year, month, day).ok())
        .flatten()
}

pub(crate) fn weekday(text: &str) -> Option<Weekday> {
    let text = text.trim();
    WEEKDAYS
        .iter()
        .find(|(name, _)| text.len() >= 3 && name.starts_with(text))
        .map(|(_, weekday)| *weekday)
}

pub(crate) fn month(text: &str) -> Option<i8> {
    let text = text.trim().trim_end_matches('.');
    if text.len() < 3 {
        return None;
    }
    let at = MONTHS.iter().position(|name| name.starts_with(text))?;
    i8::try_from(at + 1).ok()
}

pub(crate) fn month_name(month: i8) -> &'static str {
    MONTHS
        .get(usize::try_from(month - 1).unwrap_or(0))
        .copied()
        .unwrap_or("january")
}

/// `3 weeks`, `4 hours`, `2h 30m`, `1 year 2 months`; None where any piece isn't a span.
pub(crate) fn span(text: &str) -> Option<Span> {
    let mut span = Span::new();
    let mut pieces = 0;
    let mut words = text.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let number_end = word
            .find(|character: char| !(character.is_ascii_digit() || character == '.'))
            .unwrap_or(word.len());
        let (number, unit) = match number_end {
            0 if word == "a" || word == "an" => ("1", words.next()?),
            0 => return None,
            end if end == word.len() => (word, words.next()?),
            end => (&word[..end], &word[end..]),
        };
        let amount: f64 = number.parse().ok()?;
        span = add(span, amount, unit.trim_end_matches(','))?;
        pieces += 1;
        if words.peek() == Some(&"and") {
            words.next();
        }
    }
    (pieces > 0).then_some(span)
}

fn add(span: Span, amount: f64, unit: &str) -> Option<Span> {
    let whole = amount.trunc() as i64;
    let whole_only = amount.fract() == 0.0;
    let seconds = |per: f64| {
        span.checked_add(Span::new().seconds((amount * per).round() as i64))
            .ok()
    };
    match unit {
        "s" | "sec" | "secs" | "second" | "seconds" => seconds(1.0),
        "m" | "min" | "mins" | "minute" | "minutes" => seconds(60.0),
        "h" | "hr" | "hrs" | "hour" | "hours" => seconds(3_600.0),
        "d" | "day" | "days" if whole_only => Some(span.days(span.get_days() as i64 + whole)),
        "w" | "wk" | "wks" | "week" | "weeks" if whole_only => {
            Some(span.weeks(span.get_weeks() as i64 + whole))
        }
        "mo" | "month" | "months" if whole_only => {
            Some(span.months(span.get_months() as i64 + whole))
        }
        "y" | "yr" | "yrs" | "year" | "years" if whole_only => {
            Some(span.years(span.get_years() as i64 + whole))
        }
        "d" | "day" | "days" => seconds(86_400.0),
        "w" | "wk" | "wks" | "week" | "weeks" => seconds(604_800.0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn times_of_day() {
        assert_eq!(clock("5pm"), Time::new(17, 0, 0, 0).ok());
        assert_eq!(clock("3:45 pm"), Time::new(15, 45, 0, 0).ok());
        assert_eq!(clock("12am"), Time::new(0, 0, 0, 0).ok());
        assert_eq!(clock("17:30"), Time::new(17, 30, 0, 0).ok());
        assert_eq!(clock("noon"), Time::new(12, 0, 0, 0).ok());
        assert_eq!(clock("5"), None);
        assert_eq!(clock("13pm"), None);
    }

    #[test]
    fn days() {
        let today = date(2026, 12, 16);
        assert_eq!(day("tomorrow", today, true), Some(date(2026, 12, 17)));
        assert_eq!(day("monday", today, true), Some(date(2026, 12, 21)));
        assert_eq!(day("last monday", today, true), Some(date(2026, 12, 14)));
        assert_eq!(day("31 mar", today, true), Some(date(2027, 3, 31)));
        assert_eq!(day("march 31st", today, true), Some(date(2027, 3, 31)));
        assert_eq!(day("aug 5, 2027", today, true), Some(date(2027, 8, 5)));
        assert_eq!(day("2024-03-15", today, true), Some(date(2024, 3, 15)));
        assert_eq!(day("march", today, false), Some(date(2026, 3, 1)));
        assert_eq!(day("march", today, true), Some(date(2027, 3, 1)));
        assert_eq!(day("december", today, true), Some(date(2027, 12, 1)));
        assert_eq!(day("mon", today, true), Some(date(2026, 12, 21)));
        assert_eq!(day("mo", today, true), None);
    }

    #[test]
    fn spans() {
        assert_eq!(span("3 weeks").map(|span| span.get_weeks()), Some(3));
        assert_eq!(span("2h 30m").map(|span| span.get_seconds()), Some(9_000));
        assert_eq!(span("an hour").map(|span| span.get_seconds()), Some(3_600));
        assert_eq!(
            span("1 year and 2 months").map(|span| (span.get_years(), span.get_months())),
            Some((1, 2))
        );
        assert!(span("tokyo").is_none());
    }
}
