//! The local date and time of day and the user's first day of the week, for the calendar kit
//! and the clipboard palette's sections. All are cheap enough to read on every render.

use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
};
use windows::core::PCWSTR;

use model::calendar::{Date, Weekday};

pub fn today() -> Date {
    let now = unsafe { GetLocalTime() };
    Date::new(i32::from(now.wYear), now.wMonth as u8, now.wDay as u8)
}

/// Seconds since local midnight.
pub fn seconds_into_day() -> u64 {
    let now = unsafe { GetLocalTime() };
    u64::from(now.wHour) * 3_600 + u64::from(now.wMinute) * 60 + u64::from(now.wSecond)
}

/// How far local time is ahead of UTC, in seconds, as it is now (daylight saving included).
pub fn utc_offset() -> i64 {
    let ticks = |time| {
        let mut file = FILETIME::default();
        unsafe { SystemTimeToFileTime(&time, &mut file) }.ok()?;
        Some((i64::from(file.dwHighDateTime) << 32) | i64::from(file.dwLowDateTime))
    };
    let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    match (ticks(local), ticks(utc)) {
        // Rounded to the minute: the two reads are a moment apart.
        (Some(local), Some(utc)) => ((local - utc) / 10_000_000 + 30).div_euclid(60) * 60,
        _ => 0,
    }
}

/// The first day of the week in the user's regional settings, or Monday if they can't be read.
pub fn first_weekday() -> Weekday {
    let mut value = [0u16; 4];
    // A null name is LOCALE_NAME_USER_DEFAULT; the value is "0" for Monday up to "6" for Sunday.
    let written =
        unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_IFIRSTDAYOFWEEK, Some(&mut value)) };
    match (
        written,
        char::from_u32(u32::from(value[0])).and_then(|c| c.to_digit(10)),
    ) {
        (1.., Some(digit @ 0..=6)) => Weekday::from_index(digit),
        _ => Weekday::Monday,
    }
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
    // 100 ns ticks since 1601, the epoch FILETIME counts from.
    const UNIX_IN_TICKS: u64 = 116_444_736_000_000_000;
    let since_unix = time.duration_since(UNIX_EPOCH).ok()?;
    let ticks = UNIX_IN_TICKS + u64::try_from(since_unix.as_nanos() / 100).ok()?;
    let utc = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut universal, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&utc, &mut universal).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &universal, &mut local).ok()?;
    }
    let byte = |v: u16| u8::try_from(v).ok();
    Some(Local {
        year: local.wYear,
        month: byte(local.wMonth)?,
        day: byte(local.wDay)?,
        hour: byte(local.wHour)?,
        minute: byte(local.wMinute)?,
        second: byte(local.wSecond)?,
    })
}
