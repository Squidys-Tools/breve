//! Dates, times and offsets as the calculator writes them.

use jiff::Zoned;
use jiff::civil::{Date, Weekday};

use super::parse::month_name;

/// `5:43 PM`, or `17:43` on a 24-hour clock.
pub(crate) fn time_text(zoned: &Zoned, hour_24: bool) -> String {
    let (hour, minute) = (zoned.hour(), zoned.minute());
    if hour_24 {
        return format!("{hour:02}:{minute:02}");
    }
    let meridiem = if hour < 12 { "AM" } else { "PM" };
    let hour = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    format!("{hour}:{minute:02} {meridiem}")
}

/// `Monday, 21 December 2026`.
pub(crate) fn date_text(date: Date) -> String {
    format!(
        "{}, {} {} {}",
        weekday_name(date.weekday()),
        date.day(),
        capital(month_name(date.month())),
        date.year()
    )
}

/// `Mon 26 Oct 2026`.
pub(crate) fn short_date(date: Date) -> String {
    format!(
        "{} {} {} {}",
        &weekday_name(date.weekday())[..3],
        date.day(),
        &capital(month_name(date.month()))[..3],
        date.year()
    )
}

/// `GMT+9`, `GMT+5:30`, `GMT`.
pub(crate) fn offset_text(zoned: &Zoned) -> String {
    let seconds = zoned.offset().seconds();
    if seconds == 0 {
        return "GMT".to_string();
    }
    let sign = if seconds < 0 { '-' } else { '+' };
    let (hours, minutes) = (seconds.abs() / 3_600, seconds.abs() % 3_600 / 60);
    match minutes {
        0 => format!("GMT{sign}{hours}"),
        minutes => format!("GMT{sign}{hours}:{minutes:02}"),
    }
}

/// How far `to` is ahead of or behind `from`: `is 9 hours ahead`, `is 5:30 hours behind`.
pub(crate) fn offset_gap(from: &Zoned, to: &Zoned) -> String {
    let seconds = to.offset().seconds() - from.offset().seconds();
    if seconds == 0 {
        return "is the same time".to_string();
    }
    let (hours, minutes) = (seconds.abs() / 3_600, seconds.abs() % 3_600 / 60);
    let amount = match (hours, minutes) {
        (1, 0) => "1 hour".to_string(),
        (hours, 0) => format!("{hours} hours"),
        (hours, minutes) => format!("{hours}:{minutes:02} hours"),
    };
    let side = if seconds > 0 { "ahead" } else { "behind" };
    format!("is {amount} {side}")
}

/// Whole days from `from` to `to`, negative when `to` is earlier.
pub(crate) fn whole_days(from: Date, to: Date) -> i64 {
    from.until((jiff::Unit::Day, to))
        .map_or(0, |span| i64::from(span.get_days()))
}

/// `number` with at most `places` decimals and no trailing zeros.
pub(crate) fn trim(number: f64, places: usize) -> String {
    let text = format!("{number:.places$}");
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_string(),
        false => text,
    }
}

fn weekday_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

fn capital(word: &str) -> String {
    let mut characters = word.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}
