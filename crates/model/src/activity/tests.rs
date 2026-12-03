use super::*;

fn downloading(name: &str, bytes: u64) -> Activity {
    Activity::Downloading {
        name: name.into(),
        bytes,
    }
}

fn names(a: &Activities) -> Vec<String> {
    a.shown()
        .map(|(_, a)| match a {
            Activity::Downloading { name, .. }
            | Activity::Downloaded { name, .. }
            | Activity::Connected { name, .. }
            | Activity::Disconnected { name, .. }
            | Activity::Archiving { name, .. }
            | Activity::ArchiveFailed { name, .. } => name.clone(),
            Activity::PhaseOver { ended } => format!("{ended:?}"),
            Activity::Notified { title, .. } => title.clone(),
            Activity::Countdown { what, .. } => format!("{what:?}"),
        })
        .collect()
}

#[test]
fn countdowns_follow_what_the_droplets_say_runs() {
    let t = Instant::now();
    let mut a = Activities::default();
    let focus = |ends| Activity::Countdown {
        what: Countdown::Focus,
        ends,
    };
    let awake = Activity::Countdown {
        what: Countdown::Awake,
        ends: None,
    };
    let (timer, stay) = (Key::Countdown("pomodoro"), Key::Countdown("awake"));
    let ends = Some(t + Duration::from_secs(1500));
    assert!(a.sync_countdowns(vec![(timer.clone(), focus(ends))], t));
    assert!(!a.sync_countdowns(vec![(timer.clone(), focus(ends))], t));
    a.set(
        Key::Timer,
        Activity::PhaseOver {
            ended: Phase::Break,
        },
        t,
    );
    assert!(a.sync_countdowns(vec![(timer, focus(ends)), (stay.clone(), awake.clone())], t));
    assert_eq!(names(&a), ["Awake", "Break"]);
    assert!(a.expire(t + HELD - Duration::from_secs(1)));
    assert_eq!(
        names(&a),
        ["Awake", "Focus"],
        "the phase's end passed; only stopping ends a countdown, long after its end"
    );

    let paused = t + Duration::from_secs(60);
    assert!(a.sync_countdowns(vec![(stay, awake)], paused));
    assert_eq!(names(&a), ["Awake"]);
    assert!(a.sync_countdowns(Vec::new(), paused));
    assert!(a.is_empty());
}

#[test]
fn a_download_stays_while_it_grows_then_lingers() {
    let t = Instant::now();
    let mut a = Activities::default();
    for s in 0..10 {
        let at = t + Duration::from_secs(s * 59);
        assert!(!a.expire(at));
        a.set(Key::Download(1), downloading("a.zip", s), at);
    }

    let done = t + Duration::from_secs(600);
    a.set(
        Key::Download(1),
        Activity::Downloaded {
            name: "a.zip".into(),
            path: "a.zip".into(),
        },
        done,
    );
    assert_eq!(a.next_expiry(), Some(done + LINGER));
    assert!(!a.expire(done + LINGER - Duration::from_millis(1)));
    assert!(a.expire(done + LINGER));
    assert!(a.is_empty());

    a.set(Key::Download(2), downloading("b.zip", 0), done);
    assert!(!a.expire(done + STALL - Duration::from_millis(1)));
    assert!(a.expire(done + STALL));
}

#[test]
fn newest_first_two_at_a_time_and_growth_keeps_its_place() {
    let t = Instant::now();
    let mut a = Activities::default();
    a.set(Key::Download(1), downloading("one", 0), t);
    a.set(Key::Download(2), downloading("two", 0), t);
    a.set(Key::Download(3), downloading("three", 0), t);
    assert_eq!(names(&a), ["three", "two"]);

    a.set(Key::Download(1), downloading("one", 500), t);
    assert_eq!(names(&a), ["three", "two"]);

    a.set(
        Key::Download(1),
        Activity::Downloaded {
            name: "one".into(),
            path: "one".into(),
        },
        t,
    );
    assert_eq!(names(&a), ["one", "three"]);

    a.remove(&Key::Download(3));
    assert_eq!(names(&a), ["one", "two"]);
}

fn connected(power: Option<Power>) -> Activity {
    Activity::Connected {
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
    let mut a = Activities::default();
    let key = Key::Device("{c0}".into());
    a.set(key.clone(), connected(None), t);
    assert!(a.card().is_some());
    assert_eq!(a.next_expiry(), Some(t + CARD));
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
    assert_eq!(a.next_expiry(), Some(t + CARD + LINGER));
    assert!(a.expire(t + CARD + LINGER));
}

#[test]
fn a_connected_device_comes_back_without_its_card_only_when_its_battery_falls_low() {
    let t = Instant::now();
    let mut a = Activities::default();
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
fn a_passing_activity_is_replaced_by_the_next() {
    let t = Instant::now();
    let mut a = Activities::default();
    let over = |ended| Activity::PhaseOver { ended };
    a.set(Key::Timer, over(Phase::Focus), t);
    a.set(Key::Timer, over(Phase::Break), t + LINGER / 2);
    assert_eq!(names(&a), ["Break"]);
    assert!(!a.expire(t + LINGER));
    assert!(a.expire(t + LINGER / 2 + LINGER));

    let notified = |title: &str| Activity::Notified {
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
    let mut a = Activities::default();
    let running = |percent| Activity::Archiving {
        verb: Verb::Zip,
        name: "photos".into(),
        percent,
    };
    a.set(Key::Archive(1), running(1), t);
    a.set(Key::Download(1), downloading("a.zip", 0), t);
    let later = t + STALL * 2;
    a.set(Key::Archive(1), running(40), later);
    assert_eq!(names(&a), ["a.zip", "photos"], "progress keeps its place");
    assert!(a.expire(later), "the stalled download went");
    assert!(!a.expire(later + JOB - Duration::from_millis(1)));

    a.set(Key::Archive(2), running(3), later);
    let failed = Activity::ArchiveFailed {
        verb: Verb::Extract,
        name: "photos".into(),
    };
    a.set(Key::Archive(1), failed, later);
    assert_eq!(names(&a), ["photos", "photos"]);
    assert_eq!(a.shown().next().map(|(k, _)| k), Some(&Key::Archive(1)));
    a.remove(&Key::Archive(2));
    assert_eq!(a.next_expiry(), Some(later + FAILED));
    assert!(a.expire(later + FAILED));
    assert!(a.is_empty());
}
