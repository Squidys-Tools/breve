//! The local date and time of day and the first day of the week, from the C library's idea of
//! local time (`TZ` and `/etc/localtime`).

use std::time::{SystemTime, UNIX_EPOCH};

use model::calendar::{Date, Weekday};

fn local_now() -> Option<libc::tm> {
    broken_down(SystemTime::now())
}

fn broken_down(time: SystemTime) -> Option<libc::tm> {
    let seconds = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let seconds = libc::time_t::try_from(seconds).ok()?;
    // SAFETY: `localtime_r` reads `seconds` and writes `tm`, plain old data alive for the call.
    unsafe {
        let mut tm = std::mem::zeroed::<libc::tm>();
        (!libc::localtime_r(&seconds, &mut tm).is_null()).then_some(tm)
    }
}

pub fn today() -> Date {
    match local_now() {
        Some(tm) => Date::new(tm.tm_year + 1900, (tm.tm_mon + 1) as u8, tm.tm_mday as u8),
        None => Date::new(1970, 1, 1),
    }
}

/// Seconds since local midnight.
pub fn seconds_into_day() -> u64 {
    local_now().map_or(0, |tm| {
        (tm.tm_hour as u64) * 3_600 + (tm.tm_min as u64) * 60 + tm.tm_sec as u64
    })
}

/// How far local time is ahead of UTC, in seconds, as it is now (daylight saving included).
pub fn utc_offset() -> i64 {
    local_now().map_or(0, |tm| tm.tm_gmtoff)
}

/// Monday until the locale's own first day is read.
pub fn first_weekday() -> Weekday {
    Weekday::Monday
}

/// A moment in local time, to the second.
pub struct Local {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// `time` in local time, as it was then (daylight saving included).
pub fn local(time: SystemTime) -> Option<Local> {
    let tm = broken_down(time)?;
    let byte = |v: i32| u8::try_from(v).ok();
    Some(Local {
        year: u16::try_from(tm.tm_year + 1900).ok()?,
        month: byte(tm.tm_mon + 1)?,
        day: byte(tm.tm_mday)?,
        hour: byte(tm.tm_hour)?,
        minute: byte(tm.tm_min)?,
        second: byte(tm.tm_sec)?,
    })
}
