//! Moments as numbers: ISO timestamps, unix time, and hours of work.

use jiff::Timestamp;
use jiff::civil::Date;

use super::parse::span;
use super::show::{date_text, trim};
use super::{Here, answer, count, moment, workdays};
use crate::calc::Worked;

/// ISO moments (`2024-03-15T14:30:00Z`), unix timestamps (`1700000000 to date`,
/// `from 1700000000 to 1700003600`) and the time now as one (`unix time`).
pub(super) fn timestamps(query: &str, here: &Here) -> Option<Worked> {
    if matches!(
        query,
        "unix" | "unix time" | "timestamp" | "now to unix" | "epoch"
    ) {
        return Some(answer(here.now.timestamp().as_second().to_string(), None));
    }
    if query.contains('t')
        && query.contains(':')
        && let Ok(timestamp) = query.to_uppercase().parse::<Timestamp>()
    {
        let zoned = timestamp.to_zoned(here.now.time_zone().clone());
        return Some(moment(&zoned, None, here));
    }
    if let Some(rest) = query.strip_prefix("from ")
        && let Some((start, end)) = rest.split_once(" to ")
        && let (Some(start), Some(end)) = (unix(start), unix(end))
    {
        let seconds = end.as_second() - start.as_second();
        return Some(answer(crate::calc::spans::timespan(seconds as f64)?, None));
    }
    let number = query
        .strip_suffix(" to date")
        .or_else(|| query.strip_suffix(" to time"))
        .or_else(|| query.strip_prefix("unix "))
        .or_else(|| query.strip_prefix("timestamp "))?;
    let timestamp = unix(number)?;
    let zoned = timestamp.to_zoned(here.now.time_zone().clone());
    let mut worked = moment(&zoned, None, here);
    worked.value = format!("{} {}", date_text(zoned.date()), worked.value);
    worked.detail = Some(format!("{timestamp}"));
    Some(worked)
}

/// Seconds since 1970, or milliseconds when it has 13 digits.
fn unix(text: &str) -> Option<Timestamp> {
    let text = text.trim();
    let number: i64 = text.parse().ok()?;
    match text.len() {
        9..=11 => Timestamp::from_second(number).ok(),
        12..=13 => Timestamp::from_millisecond(number).ok(),
        _ => None,
    }
}

/// `workhours in 2026` (eight a workday) and `55h in workdays`.
pub(super) fn work_hours(query: &str, here: &Here) -> Option<Worked> {
    if let Some(year) = query
        .strip_prefix("workhours in ")
        .or_else(|| query.strip_prefix("work hours in "))
    {
        let year: i16 = match year {
            "this year" => here.now.date().year(),
            year => year.parse().ok()?,
        };
        let days = workdays(Date::new(year, 1, 1).ok()?, Date::new(year + 1, 1, 1).ok()?);
        return Some(answer(
            count(days * 8, "hour"),
            Some(count(days, "workday")),
        ));
    }
    let hours = query
        .strip_suffix(" in workdays")
        .or_else(|| query.strip_suffix(" to workdays"))?;
    let seconds = span(hours)?.total(jiff::Unit::Second).ok()?;
    let days = seconds / 3_600.0 / 8.0;
    Some(answer(
        format!("{} workdays", trim(days, 3)),
        Some("8 hours a workday".into()),
    ))
}
