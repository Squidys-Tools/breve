//! The local date and time of day and the user's first day of the week, for the calendar widget
//! and the clipboard palette's sections. All are cheap enough to read on every render.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::System::Time::SystemTimeToFileTime;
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
