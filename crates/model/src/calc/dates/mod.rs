//! Dates, times and time zones, as Raycast reads them: `time in tokyo`, `5pm ldn in sf`,
//! `time diff paris`, `monday in 3 weeks`, `days until 31 mar`, `days left in this month`,
//! `week 44 2026`, `10pm to 2am`, unix timestamps and work hours. The moment is the caller's:
//! nothing here reads the clock.

mod parse;
mod places;
mod show;
mod stamps;

use jiff::civil::{Date, Weekday};
use jiff::{Span, ToSpan, Zoned};

pub(crate) use places::Places;

use super::Worked;
use parse::{clock, day, span};
use show::{date_text, offset_gap, offset_text, time_text, whole_days};

/// What the answers are relative to: now, where the user is, and how they read the clock.
pub(crate) struct Here<'a> {
    pub(crate) now: &'a Zoned,
    pub(crate) places: &'a Places,
    pub(crate) hour_24: bool,
}

/// The answer to a date or time query, or None where `query` is none.
pub(crate) fn work(query: &str, here: &Here) -> Option<Worked> {
    let query = query.trim().to_lowercase();
    let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
    let query = query.as_str();
    now_words(query, here)
        .or_else(|| time_in(query, here))
        .or_else(|| difference(query, here))
        .or_else(|| counts(query, here))
        .or_else(|| left_in(query, here))
        .or_else(|| week(query, here))
        .or_else(|| stamps::timestamps(query, here))
        .or_else(|| stamps::work_hours(query, here))
        .or_else(|| clocks(query, here))
        .or_else(|| days(query, here))
}

pub(crate) fn answer(value: String, detail: Option<String>) -> Worked {
    Worked {
        value,
        approximate: false,
        detail,
    }
}

/// A moment shown as a time, with its day and zone under it.
pub(crate) fn moment(zoned: &Zoned, place: Option<&str>, here: &Here) -> Worked {
    let today = here.now.date();
    let date = zoned.date();
    let day = if date == today {
        "Today".to_string()
    } else if today.tomorrow().ok() == Some(date) {
        "Tomorrow".to_string()
    } else if today.yesterday().ok() == Some(date) {
        "Yesterday".to_string()
    } else {
        date_text(date)
    };
    let mut detail = vec![day];
    if let Some(place) = place {
        detail.push(format!("{place} ({})", offset_text(zoned)));
    }
    answer(
        time_text(zoned, here.hour_24),
        Some(detail.join(" \u{b7} ")),
    )
}

fn now_words(query: &str, here: &Here) -> Option<Worked> {
    match query {
        "now" | "time" | "time now" | "current time" | "what time is it" => {
            Some(moment(here.now, None, here))
        }
        "today" | "date" | "today's date" | "todays date" => {
            Some(answer(date_text(here.now.date()), None))
        }
        "tomorrow" => Some(answer(date_text(here.now.date().tomorrow().ok()?), None)),
        "yesterday" => Some(answer(date_text(here.now.date().yesterday().ok()?), None)),
        _ => None,
    }
}

/// `time in tokyo`, `tokyo time`, `time in 4 hours`, `time in 4 hours in san francisco`,
/// `time in brisbane + 4 hours`.
fn time_in(query: &str, here: &Here) -> Option<Worked> {
    let rest = query
        .strip_prefix("time in ")
        .or_else(|| query.strip_prefix("time at "))
        .or_else(|| query.strip_prefix("what time in "))
        .or_else(|| query.strip_prefix("what time is it in "))
        .or_else(|| query.strip_suffix(" time"))?;
    if let Some(later) = span(rest) {
        let zoned = here.now.checked_add(later).ok()?;
        return Some(moment(&zoned, None, here));
    }
    if let Some((later, place)) = rest.rsplit_once(" in ")
        && let Some(later) = span(later)
        && let Some(place) = here.places.find(place)
    {
        let zoned = here
            .now
            .with_time_zone(place.zone)
            .checked_add(later)
            .ok()?;
        return Some(moment(&zoned, Some(&place.name), here));
    }
    for sign in [" + ", " - "] {
        if let Some((place, later)) = rest.split_once(sign)
            && let Some(place) = here.places.find(place)
            && let Some(later) = span(later)
        {
            let later = if sign == " - " { later.negate() } else { later };
            let zoned = here
                .now
                .with_time_zone(place.zone)
                .checked_add(later)
                .ok()?;
            return Some(moment(&zoned, Some(&place.name), here));
        }
    }
    let place = here.places.find(rest)?;
    let zoned = here.now.with_time_zone(place.zone);
    Some(moment(&zoned, Some(&place.name), here))
}

/// `time diff paris`, `diff tokyo`, `time difference between london and sf`.
fn difference(query: &str, here: &Here) -> Option<Worked> {
    let rest = query
        .strip_prefix("time difference between ")
        .or_else(|| query.strip_prefix("time difference "))
        .or_else(|| query.strip_prefix("time diff "))
        .or_else(|| query.strip_prefix("diff "))?;
    let (from, to) = match rest.split_once(" and ") {
        Some((from, to)) => (here.places.find(from)?, here.places.find(to)?),
        None => (
            places::Place {
                zone: here.now.time_zone().clone(),
                name: "Here".to_string(),
            },
            here.places.find(rest)?,
        ),
    };
    let from_zoned = here.now.with_time_zone(from.zone);
    let to_zoned = here.now.with_time_zone(to.zone);
    let gap = offset_gap(&from_zoned, &to_zoned);
    Some(answer(
        format!("{} {gap}", to.name),
        Some(format!(
            "{} {} \u{b7} {} {}",
            to.name,
            time_text(&to_zoned, here.hour_24),
            from.name,
            time_text(&from_zoned, here.hour_24)
        )),
    ))
}

/// `days until 31 mar`, `days since march`, `weeks until christmas`, `workdays until friday`.
fn counts(query: &str, here: &Here) -> Option<Worked> {
    let query = query.strip_prefix("how many ").unwrap_or(query);
    let (unit, rest) = query.split_once(' ')?;
    let (future, target) = ["until ", "till ", "to ", "before "]
        .iter()
        .find_map(|word| rest.strip_prefix(word).map(|target| (true, target)))
        .or_else(|| {
            ["since ", "from ", "after "]
                .iter()
                .find_map(|word| rest.strip_prefix(word).map(|target| (false, target)))
        })?;
    let today = here.now.date();
    let target = day(target, today, future)?;
    let (from, to) = if target >= today {
        (today, target)
    } else {
        (target, today)
    };
    let value = match unit {
        "days" | "day" => count(whole_days(from, to), "day"),
        "weeks" | "week" => {
            let days = whole_days(from, to);
            format!("{} weeks {} days", days / 7, days % 7)
        }
        "workdays" | "weekdays" | "business days" => count(workdays(from, to), "workday"),
        "months" => {
            let span = from.until((jiff::Unit::Month, to)).ok()?;
            format!("{} months {} days", span.get_months(), span.get_days())
        }
        "hours" => count(whole_days(from, to) * 24, "hour"),
        _ => return None,
    };
    Some(answer(value, Some(date_text(target))))
}

pub(crate) fn count(number: i64, unit: &str) -> String {
    match number {
        1 => format!("1 {unit}"),
        number => format!("{number} {unit}s"),
    }
}

/// Monday to Friday in `[from, to)`.
pub(crate) fn workdays(from: Date, to: Date) -> i64 {
    let days = whole_days(from, to);
    let weeks = days / 7;
    let mut count = weeks * 5;
    let mut date = from.checked_add((weeks * 7).days()).unwrap_or(to);
    while date < to {
        if !matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday) {
            count += 1;
        }
        let Ok(next) = date.tomorrow() else {
            break;
        };
        date = next;
    }
    count
}

/// `days left in this month`, `workdays left in the year`, `time left in the day`.
fn left_in(query: &str, here: &Here) -> Option<Worked> {
    let (unit, period) = query.split_once(" left in ")?;
    let period = period
        .trim_start_matches("this ")
        .trim_start_matches("the ")
        .trim_start_matches("a ");
    let today = here.now.date();
    let end = match period {
        "day" | "today" => today.tomorrow().ok()?,
        "week" => today.nth_weekday(1, Weekday::Monday).ok()?,
        "month" => today.last_of_month().tomorrow().ok()?,
        "quarter" => {
            let first = Date::new(today.year(), (today.month() - 1) / 3 * 3 + 1, 1).ok()?;
            first.checked_add(3.months()).ok()?
        }
        "year" => Date::new(today.year() + 1, 1, 1).ok()?,
        _ => return None,
    };
    let value = match unit {
        "time" | "hours" => {
            let end = end.to_zoned(here.now.time_zone().clone()).ok()?;
            let seconds = here.now.until(&end).ok()?.total(jiff::Unit::Second).ok()?;
            super::spans::timespan(seconds.floor())?
        }
        "days" => count(whole_days(today, end), "day"),
        "workdays" | "weekdays" | "business days" => count(workdays(today, end), "workday"),
        "weeks" => {
            let days = whole_days(today, end);
            format!("{} weeks {} days", days / 7, days % 7)
        }
        _ => return None,
    };
    Some(answer(value, Some(format!("Until {}", date_text(end)))))
}

/// `week 44 2026`: its Monday to Sunday. `week` or `week number`: this one.
fn week(query: &str, here: &Here) -> Option<Worked> {
    if matches!(
        query,
        "week" | "week number" | "what week is it" | "current week"
    ) {
        let week = here.now.date().iso_week_date();
        return Some(answer(
            format!("Week {}", week.week()),
            Some(format!("{}", week.year())),
        ));
    }
    let rest = query.strip_prefix("week ")?;
    let mut words = rest.split_whitespace();
    let number: i8 = words.next()?.parse().ok()?;
    let year: i16 = match words.next() {
        Some(year) => year.parse().ok()?,
        None => here.now.date().year(),
    };
    if words.next().is_some() {
        return None;
    }
    let monday = jiff::civil::ISOWeekDate::new(year, number, Weekday::Monday)
        .ok()?
        .date();
    let sunday = monday.checked_add(6.days()).ok()?;
    Some(answer(
        format!(
            "{} \u{2013} {}",
            show::short_date(monday),
            show::short_date(sunday)
        ),
        Some(format!("Week {number} of {year}")),
    ))
}

/// `5pm ldn in sf`, `3pm pst`, `17:00 in tokyo`, `10pm to 2am`, `3:45pm + 5`.
fn clocks(query: &str, here: &Here) -> Option<Worked> {
    let rest = query.strip_prefix("from ").unwrap_or(query);
    if let Some((start, end)) = rest.split_once(" to ")
        && let (Some(start), Some(end)) = (clock(start), clock(end))
    {
        let mut seconds = end.duration_since(start).as_secs_f64();
        if seconds < 0.0 {
            seconds += 86_400.0;
        }
        return Some(answer(super::spans::timespan(seconds)?, None));
    }
    for sign in [" + ", " - "] {
        if let Some((start, later)) = query.split_once(sign)
            && let Some(start) = clock(start)
        {
            let later = match later.parse::<i64>() {
                Ok(hours) => hours.hours(),
                Err(_) => span(later)?,
            };
            let later = if sign == " - " { later.negate() } else { later };
            let zoned = here
                .now
                .with()
                .time(start)
                .build()
                .ok()?
                .checked_add(later)
                .ok()?;
            return Some(moment(&zoned, None, here));
        }
    }
    let (from, to) = match query
        .rsplit_once(" in ")
        .or_else(|| query.rsplit_once(" to "))
    {
        Some((from, to)) => (from, Some(here.places.find(to)?)),
        None => (query, None),
    };
    let (time, source) = split_clock(from)?;
    let source_zone = match source {
        Some(source) => here.places.find(source)?.zone,
        None if to.is_some() => here.now.time_zone().clone(),
        None => return None,
    };
    let at = here
        .now
        .with_time_zone(source_zone)
        .with()
        .time(time)
        .build()
        .ok()?;
    match to {
        Some(place) => Some(moment(
            &at.with_time_zone(place.zone),
            Some(&place.name),
            here,
        )),
        None => Some(moment(
            &at.with_time_zone(here.now.time_zone().clone()),
            Some("Here"),
            here,
        )),
    }
}

/// A clock at the start of `text` and the place after it: `5pm ldn` is `(17:00, Some("ldn"))`.
fn split_clock(text: &str) -> Option<(jiff::civil::Time, Option<&str>)> {
    let words: Vec<&str> = text.split(' ').collect();
    for taken in (1..=words.len().min(2)).rev() {
        let head = words[..taken].join(" ");
        if let Some(time) = clock(&head) {
            let rest = words[taken..].join(" ");
            let source = (!rest.is_empty()).then(|| &text[text.len() - rest.len()..]);
            return Some((time, source));
        }
    }
    None
}

/// `monday in 3 weeks`, `in 10 days`, `3 weeks from now`, `2 days ago`, `august 5 + 5`,
/// `31 mar`.
fn days(query: &str, here: &Here) -> Option<Worked> {
    let today = here.now.date();
    let (start, later) = if let Some(later) = query.strip_prefix("in ") {
        (today, span(later)?)
    } else if let Some(later) = query
        .strip_suffix(" from now")
        .or_else(|| query.strip_suffix(" from today"))
        .or_else(|| query.strip_suffix(" later"))
    {
        (today, span(later)?)
    } else if let Some(earlier) = query.strip_suffix(" ago") {
        (today, span(earlier)?.negate())
    } else if let Some((start, later)) = query.rsplit_once(" in ")
        && let Some(later) = span(later)
    {
        (day(start, today, true)?, later)
    } else if let Some((start, later)) = query.split_once(" + ").or_else(|| query.split_once(" - "))
    {
        let later = match later.parse::<i64>() {
            Ok(days) => days.days(),
            Err(_) => span(later)?,
        };
        let later = if query.contains(" - ") {
            later.negate()
        } else {
            later
        };
        (day(start, today, true)?, later)
    } else {
        let date = day(query, today, true)?;
        if parse::month(query).is_some() {
            return None;
        }
        (date, Span::new())
    };
    if later.get_hours() != 0 || later.get_minutes() != 0 || later.get_seconds() != 0 {
        let zoned = here.now.checked_add(later).ok()?;
        return Some(moment(&zoned, None, here));
    }
    let date = start.checked_add(later).ok()?;
    let gap = whole_days(today, date);
    let relative = match gap {
        0 => "Today".to_string(),
        1 => "Tomorrow".to_string(),
        -1 => "Yesterday".to_string(),
        gap if gap > 0 => format!("In {}", count(gap, "day")),
        gap => format!("{} ago", count(-gap, "day")),
    };
    Some(answer(date_text(date), Some(relative)))
}

#[cfg(test)]
mod tests;
