use super::*;

fn downloading(name: &str, bytes: u64) -> Glance {
    Glance::Downloading {
        name: name.into(),
        bytes,
    }
}

fn names(a: &Glances) -> Vec<String> {
    a.shown().map(|(_, a)| name(a)).collect()
}

fn name(a: &Glance) -> String {
    match a {
        Glance::Downloading { name, .. }
        | Glance::Downloaded { name, .. }
        | Glance::Connected { name, .. }
        | Glance::Disconnected { name, .. }
        | Glance::Archiving { name, .. }
        | Glance::ArchiveFailed { name, .. } => name.clone(),
        Glance::PhaseOver { ended } => format!("{ended:?}"),
        Glance::Notified { title, .. } => title.clone(),
        Glance::Countdown { what, .. } => format!("{what:?}"),
        Glance::TextCopied { line } => line.clone(),
        Glance::NoText { why } => why.clone(),
        Glance::Ended(was) => format!("{} ended", name(was)),
    }
}

fn awake(ends: Option<Instant>) -> Glance {
    Glance::Countdown {
        what: Countdown::Awake,
        ends,
    }
}

#[test]
fn countdowns_follow_what_the_kits_say_runs() {
    let t = Instant::now();
    let mut a = Glances::default();
    let focus = |ends| Glance::Countdown {
        what: Countdown::Focus,
        ends,
    };
    let awake = Glance::Countdown {
        what: Countdown::Awake,
        ends: None,
    };
    let (timer, stay) = (Key::Countdown("focus"), Key::Countdown("awake"));
    let ends = Some(t + Duration::from_secs(1500));
    assert!(a.sync_countdowns(vec![(timer.clone(), focus(ends))], t));
    assert!(!a.sync_countdowns(vec![(timer.clone(), focus(ends))], t));
    a.set(
        Key::Timer,
        Glance::PhaseOver {
            ended: Phase::Break,
        },
        t,
    );
    assert!(a.sync_countdowns(vec![(timer, focus(ends)), (stay.clone(), awake.clone())], t));
    assert_eq!(names(&a), ["Awake", "Break"]);
    assert!(a.expire(t + LINGER));
    assert_eq!(names(&a), ["Awake", "Focus"]);

    let later = t + HELD - Duration::from_secs(1);
    assert!(!a.expire(later));
    assert_eq!(
        names(&a),
        ["Focus"],
        "the phase's end passed; only stopping ends a countdown, long after its end"
    );
    assert!(a.sync_countdowns(vec![(stay, awake)], later));
    assert!(!a.showing(), "the stay with no end is still tucked away");
}

#[test]
fn a_countdown_tucks_away_and_comes_back_for_its_last_moments() {
    let t = Instant::now();
    let mut a = Glances::default();
    let key = Key::Countdown("awake");
    let ends = t + Duration::from_secs(60);
    assert!(a.sync_countdowns(vec![(key.clone(), awake(Some(ends)))], t));
    assert_eq!(names(&a), ["Awake"]);
    assert_eq!(a.next_expiry(t), Some(t + GLIMPSE));

    assert!(!a.expire(t + GLIMPSE));
    assert!(!a.showing());
    assert_eq!(a.next_expiry(t + GLIMPSE), Some(ends - FINALE));
    a.expire(ends - FINALE);
    assert_eq!(names(&a), ["Awake"], "back for its end");

    assert!(a.sync_countdowns(Vec::new(), ends));
    assert!(!a.showing(), "its end was shown: nothing more");
    assert_eq!(a.next_expiry(ends), None);

    let short = t + GLIMPSE + FINALE / 2;
    a.sync_countdowns(vec![(key, awake(Some(short)))], t);
    a.expire(t + GLIMPSE);
    assert_eq!(names(&a), ["Awake"], "too short to tuck away");
}

#[test]
fn a_countdown_with_no_end_shows_once_it_ends() {
    let t = Instant::now();
    let mut a = Glances::default();
    let key = Key::Countdown("awake");
    a.sync_countdowns(vec![(key.clone(), awake(None))], t);
    a.expire(t + GLIMPSE);
    assert!(!a.showing());
    assert_eq!(a.next_expiry(t + GLIMPSE), Some(t + HELD));

    let off = t + Duration::from_secs(600);
    assert!(a.sync_countdowns(Vec::new(), off));
    assert_eq!(names(&a), ["Awake ended"]);
    assert_eq!(a.next_expiry(off), Some(off + FINALE));
    assert!(a.expire(off + FINALE));
    assert!(!a.showing());

    a.sync_countdowns(vec![(key.clone(), awake(None))], off);
    a.sync_countdowns(Vec::new(), off + GLIMPSE / 2);
    assert!(
        !a.showing(),
        "stopped while it still showed: nothing more to say"
    );

    a.sync_countdowns(vec![(key.clone(), awake(None))], off);
    a.expire(off + GLIMPSE);
    let timed = awake(Some(off + Duration::from_secs(3600)));
    a.sync_countdowns(vec![(key, timed)], off + GLIMPSE);
    assert_eq!(
        names(&a),
        ["Awake"],
        "given an end, it shows again as a new stay"
    );
}

#[test]
fn a_download_stays_while_it_grows_then_lingers() {
    let t = Instant::now();
    let mut a = Glances::default();
    for s in 0..10 {
        let at = t + Duration::from_secs(s * 59);
        assert!(!a.expire(at));
        a.set(Key::Download(1), downloading("a.zip", s), at);
    }

    let done = t + Duration::from_secs(600);
    a.set(
        Key::Download(1),
        Glance::Downloaded {
            name: "a.zip".into(),
            path: "a.zip".into(),
        },
        done,
    );
    assert_eq!(
        a.next_expiry(done),
        Some(done + FINALE),
        "it had tucked away: its end shows longer"
    );
    assert!(!a.expire(done + FINALE - Duration::from_millis(1)));
    assert!(a.expire(done + FINALE));
    assert!(!a.showing());

    let quick = done + Duration::from_secs(5);
    a.set(Key::Download(2), downloading("b.zip", 0), done);
    let finished = Glance::Downloaded {
        name: "b.zip".into(),
        path: "b.zip".into(),
    };
    a.set(Key::Download(2), finished, quick);
    assert_eq!(a.next_expiry(quick), Some(quick + LINGER));
    a.expire(quick + LINGER);

    a.set(Key::Download(3), downloading("c.zip", 0), done);
    assert!(!a.expire(done + STALL - Duration::from_millis(1)));
    assert!(!a.showing());
    assert!(a.expire(done + STALL));
    assert_eq!(
        names(&a),
        ["c.zip ended"],
        "it stopped growing while tucked away"
    );
}

#[test]
fn newest_first_two_at_a_time_and_growth_keeps_its_place() {
    let t = Instant::now();
    let mut a = Glances::default();
    a.set(Key::Download(1), downloading("one", 0), t);
    a.set(Key::Download(2), downloading("two", 0), t);
    a.set(Key::Download(3), downloading("three", 0), t);
    assert_eq!(names(&a), ["three", "two"]);

    a.set(Key::Download(1), downloading("one", 500), t);
    assert_eq!(names(&a), ["three", "two"]);

    a.set(
        Key::Download(1),
        Glance::Downloaded {
            name: "one".into(),
            path: "one".into(),
        },
        t,
    );
    assert_eq!(names(&a), ["one", "three"]);

    a.remove(&Key::Download(3), t);
    assert_eq!(names(&a), ["one", "two"]);
}

fn connected(power: Option<Power>) -> Glance {
    Glance::Connected {
        name: "Buds".into(),
        form: Form::Buds,
        power,
    }
}

fn buds() -> (String, Form) {
    ("Buds".into(), Form::Buds)
}

#[test]
fn a_device_counts_once_opens_with_its_card_and_a_repeat_keeps_it() {
    let t = Instant::now();
    let mut a = Glances::default();
    let key = Key::Device("{c0}".into());
    a.set(key.clone(), connected(None), t);
    assert!(a.card().is_some());
    assert_eq!(a.next_expiry(t), Some(t + CARD));
    let later = t + Duration::from_secs(2);
    a.set(key.clone(), connected(None), later);
    assert_eq!(names(&a), ["Buds"]);
    assert!(a.battery(key.clone(), buds(), None, Power::Single(80), later));
    assert_eq!(
        a.card(),
        Some((&key, &connected(Some(Power::Single(80))))),
        "a late battery updates the card in place"
    );
    assert!(!a.expire(t + CARD));
    assert_eq!(a.card(), None, "the card closes into the row");
    assert_eq!(names(&a), ["Buds"]);
    assert_eq!(a.next_expiry(t + CARD), Some(t + CARD + LINGER));
    assert!(a.expire(t + CARD + LINGER));
}

#[test]
fn a_connected_device_comes_back_without_its_card_only_when_its_battery_falls_low() {
    let t = Instant::now();
    let mut a = Glances::default();
    let key = Key::Device("{c0}".into());
    let single = |p| Some(Power::Single(p));
    let mut battery = |was, p| a.battery(key.clone(), buds(), was, Power::Single(p), t);
    assert!(!battery(None, 50), "a first reading after it passed");
    assert!(!battery(single(50), 40));
    assert!(!battery(single(30), 20));
    assert!(battery(single(20), 10));
    assert_eq!(names(&a), ["Buds"]);
    assert_eq!(a.card(), None);
    a.expire(t + LINGER);
    let split = |left, right| Power::Split {
        left: Some(left),
        right: Some(right),
        case: Some(90),
    };
    let at = t + LINGER;
    assert!(!a.battery(key.clone(), buds(), Some(split(30, 25)), split(30, 21), at));
    assert!(a.battery(key, buds(), Some(split(30, 21)), split(30, 19), at));
}

#[test]
fn a_passing_glance_is_replaced_by_the_next() {
    let t = Instant::now();
    let mut a = Glances::default();
    let over = |ended| Glance::PhaseOver { ended };
    a.set(Key::Timer, over(Phase::Focus), t);
    a.set(Key::Timer, over(Phase::Break), t + LINGER / 2);
    assert_eq!(names(&a), ["Break"]);
    assert!(!a.expire(t + LINGER));
    assert!(a.expire(t + LINGER / 2 + LINGER));

    let notified = |title: &str| Glance::Notified {
        app_id: "app".into(),
        app: "App".into(),
        title: title.into(),
    };
    a.set(Key::Notification, notified("one"), t);
    a.set(Key::Notification, notified("two"), t + NOTICE / 2);
    assert_eq!(names(&a), ["two"], "one notification shows at a time");
    assert!(!a.expire(t + NOTICE));
    assert!(a.expire(t + NOTICE / 2 + NOTICE));

    // Pushed out of sight by downloads, the next notification still comes to the front.
    a.set(Key::Notification, notified("three"), t);
    a.set(Key::Download(1), downloading("a.zip", 0), t);
    a.set(Key::Download(2), downloading("b.zip", 0), t);
    a.set(Key::Notification, notified("four"), t + NOTICE / 2);
    assert_eq!(names(&a)[0], "four");
}

#[test]
fn an_archive_job_keeps_its_place_as_it_runs_and_a_failure_comes_to_the_front() {
    let t = Instant::now();
    let mut a = Glances::default();
    let running = |percent| Glance::Archiving {
        verb: Verb::Zip,
        name: "photos".into(),
        percent,
    };
    a.set(Key::Archive(1), running(1), t);
    a.set(Key::Download(1), downloading("a.zip", 0), t);
    let soon = t + GLIMPSE / 2;
    a.set(Key::Archive(1), running(40), soon);
    assert_eq!(names(&a), ["a.zip", "photos"], "progress keeps its place");

    a.set(Key::Archive(2), running(3), soon);
    let failed = Glance::ArchiveFailed {
        verb: Verb::Extract,
        name: "photos".into(),
    };
    a.set(Key::Archive(1), failed, soon);
    assert_eq!(names(&a), ["photos", "photos"]);
    assert_eq!(a.shown().next().map(|(k, _)| k), Some(&Key::Archive(1)));
    a.remove(&Key::Archive(2), soon);
    assert_eq!(a.next_expiry(soon), Some(t + GLIMPSE));
    assert!(a.expire(soon + FAILED));
    assert!(!a.showing(), "the download had tucked away by then");

    let tucked = t + GLIMPSE;
    a.set(Key::Archive(3), running(5), soon);
    a.expire(tucked + GLIMPSE);
    assert!(!a.showing());
    a.remove(&Key::Archive(3), tucked + GLIMPSE);
    assert_eq!(
        names(&a),
        ["photos ended"],
        "a job made while tucked away says so"
    );
    assert!(a.expire(tucked + GLIMPSE + FINALE));
    assert!(!a.showing());
    assert!(a.expire(t + STALL));
    assert_eq!(names(&a), ["a.zip ended"]);
}
