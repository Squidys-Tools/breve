use jiff::Zoned;
use jiff::civil::date;

use super::{Here, Places, work};

fn london_afternoon() -> Zoned {
    let zone = jiff::tz::TimeZoneDatabase::bundled()
        .get("Europe/London")
        .unwrap();
    date(2026, 12, 16).at(15, 43, 0, 0).to_zoned(zone).unwrap()
}

fn ask(query: &str) -> Option<(String, Option<String>)> {
    let places = Places::new();
    let now = london_afternoon();
    let here = Here {
        now: &now,
        places: &places,
        hour_24: false,
    };
    work(query, &here).map(|worked| (worked.value, worked.detail))
}

fn value(query: &str) -> Option<String> {
    ask(query).map(|(value, _)| value)
}

#[test]
fn the_time_somewhere_else() {
    assert_eq!(
        ask("time in tokyo"),
        Some((
            "12:43 AM".into(),
            Some("Tomorrow \u{b7} Tokyo (GMT+9)".into())
        ))
    );
    assert_eq!(value("time in São Paulo").as_deref(), Some("12:43 PM"));
    assert_eq!(value("tokyo time").as_deref(), Some("12:43 AM"));
    assert_eq!(value("time in 4 hours").as_deref(), Some("7:43 PM"));
    assert_eq!(
        value("time in 4 hours in san francisco").as_deref(),
        Some("11:43 AM")
    );
    assert_eq!(
        value("time in brisbane + 4 hours").as_deref(),
        Some("5:43 AM")
    );
    assert_eq!(value("now").as_deref(), Some("3:43 PM"));
}

#[test]
fn a_time_converted_between_places() {
    assert_eq!(value("5pm ldn in sf").as_deref(), Some("9:00 AM"));
    assert_eq!(value("9am pst in london").as_deref(), Some("5:00 PM"));
    assert_eq!(value("17:00 in tokyo").as_deref(), Some("2:00 AM"));
    assert_eq!(value("3pm est").as_deref(), Some("8:00 PM"));
}

#[test]
fn time_differences() {
    assert_eq!(
        value("time diff tokyo").as_deref(),
        Some("Tokyo is 9 hours ahead")
    );
    assert_eq!(
        value("diff new york").as_deref(),
        Some("New York is 5 hours behind")
    );
    assert_eq!(
        value("time diff delhi").as_deref(),
        Some("Delhi is 5:30 hours ahead")
    );
}

#[test]
fn clock_arithmetic() {
    assert_eq!(value("10pm to 2am").as_deref(), Some("4 hours"));
    assert_eq!(
        value("9:30am to 5pm").as_deref(),
        Some("7 hours 30 minutes")
    );
    assert_eq!(value("3:45pm + 5").as_deref(), Some("8:45 PM"));
}

#[test]
fn days_ahead_and_behind() {
    assert_eq!(
        ask("monday in 3 weeks"),
        Some(("Monday, 11 January 2027".into(), Some("In 26 days".into())))
    );
    assert_eq!(
        value("august 5 + 5").as_deref(),
        Some("Tuesday, 10 August 2027")
    );
    assert_eq!(
        value("in 10 days").as_deref(),
        Some("Saturday, 26 December 2026")
    );
    assert_eq!(
        value("2 days ago").as_deref(),
        Some("Monday, 14 December 2026")
    );
    assert_eq!(
        value("tomorrow").as_deref(),
        Some("Thursday, 17 December 2026")
    );
    assert_eq!(value("31 mar").as_deref(), Some("Wednesday, 31 March 2027"));
}

#[test]
fn counting_days() {
    assert_eq!(value("days until 31 mar").as_deref(), Some("105 days"));
    assert_eq!(value("days since march").as_deref(), Some("290 days"));
    assert_eq!(value("days until december").as_deref(), Some("350 days"));
    assert_eq!(
        value("workdays until friday").as_deref(),
        Some("2 workdays")
    );
    assert_eq!(value("days left in this month").as_deref(), Some("16 days"));
    assert_eq!(
        value("workdays left in this month").as_deref(),
        Some("12 workdays")
    );
    assert_eq!(
        value("time left in the day").as_deref(),
        Some("8 hours 17 minutes")
    );
}

#[test]
fn weeks() {
    assert_eq!(
        ask("week 44 2026"),
        Some((
            "Mon 26 Oct 2026 \u{2013} Sun 1 Nov 2026".into(),
            Some("Week 44 of 2026".into())
        ))
    );
    assert_eq!(value("week number").as_deref(), Some("Week 51"));
}

#[test]
fn timestamps() {
    assert_eq!(value("2024-03-15T14:30:00Z").as_deref(), Some("2:30 PM"));
    assert_eq!(
        value("from 1700000000 to 1700003600").as_deref(),
        Some("1 hour")
    );
    assert_eq!(
        value("1700000000 to date").as_deref(),
        Some("Tuesday, 14 November 2023 10:13 PM")
    );
}

#[test]
fn work_hours() {
    assert_eq!(value("workhours in 2023").as_deref(), Some("2080 hours"));
    assert_eq!(value("55h in workdays").as_deref(), Some("6.875 workdays"));
}

#[test]
fn what_is_no_date_has_no_answer() {
    for query in [
        "firefox",
        "time machine",
        "5",
        "may",
        "10 ft in m",
        "monday.com",
    ] {
        assert_eq!(ask(query), None, "{query}");
    }
}
