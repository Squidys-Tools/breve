use super::*;

const ALL: Controls = Controls {
    previous: true,
    play_pause: true,
    next: true,
    seek: true,
    shuffle: None,
    repeat: None,
};

fn playback(status: Status) -> Event {
    playback_at(status, Instant::now())
}

fn playback_at(status: Status, at: Instant) -> Event {
    Event::Playback {
        status,
        controls: ALL,
        at,
    }
}

fn timeline(position: u64, length: u64, at: Instant) -> Event {
    Event::Timeline(Some(Timeline {
        position: Duration::from_secs(position),
        length: Duration::from_secs(length),
        at,
    }))
}

fn playing(title: &str, artist: &str) -> NowPlaying {
    let mut media = NowPlaying::default();
    media.apply(Event::Track(Track::new(title, artist)));
    media.apply(playback(Status::Playing));
    media
}

#[test]
fn nothing_playing_shows_nothing() {
    let media = NowPlaying::default();
    assert_eq!(media.card(), None);
    assert_eq!(media.hint(), None);
}

#[test]
fn a_playing_track_shows_a_card_and_a_hint() {
    let media = playing("Song", "Band");
    let card = media.card().unwrap();
    assert_eq!(
        (card.title, card.artist, card.playing),
        ("Song", Some("Band"), true)
    );
    assert_eq!(media.hint(), Some("Song"));
}

#[test]
fn paused_keeps_the_card_but_not_the_hint() {
    let mut media = playing("Song", "Band");
    assert!(media.apply(playback(Status::Paused)));
    assert!(!media.card().unwrap().playing);
    assert_eq!(media.hint(), None);
}

#[test]
fn stopped_untitled_or_gone_shows_nothing() {
    let mut media = playing("Song", "Band");
    assert!(media.apply(playback(Status::Idle)));
    assert_eq!(media.card(), None);

    let mut media = playing("", "Band");
    assert_eq!(media.card(), None);
    assert!(!media.apply(playback(Status::Paused)));

    let mut media = playing("Song", "Band");
    assert!(media.apply(Event::Gone));
    assert_eq!(media.card(), None);
    // Playback arriving before the next track's properties shows nothing yet.
    assert!(!media.apply(playback(Status::Playing)));
}

#[test]
fn repeated_events_are_not_changes() {
    let mut media = playing("Song", "Band");
    assert!(!media.apply(Event::Track(Track::new("Song", "Band"))));
    assert!(!media.apply(playback(Status::Playing)));
    assert!(media.apply(Event::Track(Track::new("Next", "Band"))));
}

#[test]
fn the_source_shows_on_the_card_until_the_session_is_gone() {
    let mut media = playing("Song", "Band");
    assert!(media.apply(Event::Source(Some("Spotify".into()))));
    assert_eq!(media.card().unwrap().source, Some("Spotify"));
    assert!(!media.apply(Event::Source(Some("Spotify".into()))));
    media.apply(Event::Gone);
    media.apply(Event::Track(Track::new("Song", "Band")));
    media.apply(playback(Status::Playing));
    assert_eq!(media.card().unwrap().source, None);
}

#[test]
fn controls_follow_the_app() {
    let mut media = playing("Song", "Band");
    let controls = Controls {
        previous: false,
        ..ALL
    };
    let event = Event::Playback {
        status: Status::Playing,
        controls,
        at: Instant::now(),
    };
    assert!(media.apply(event));
    assert_eq!(media.card().unwrap().controls, controls);

    let shuffled = Controls {
        shuffle: Some(true),
        repeat: Some(Repeat::Off),
        ..controls
    };
    let event = |controls| Event::Playback {
        status: Status::Playing,
        controls,
        at: Instant::now(),
    };
    assert!(media.apply(event(shuffled)), "the app took shuffle");
    let repeated = Controls {
        repeat: Some(Repeat::Track),
        ..shuffled
    };
    assert!(media.apply(event(repeated)), "and repeat one");
    assert_eq!(media.card().unwrap().controls, repeated);
}

#[test]
fn repeat_steps_off_all_one_and_round() {
    assert_eq!(Repeat::Off.next(), Repeat::List);
    assert_eq!(Repeat::List.next(), Repeat::Track);
    assert_eq!(Repeat::Track.next(), Repeat::Off);
}

#[test]
fn text_is_one_trimmed_line_and_a_repeated_artist_is_dropped() {
    let track = Track::new("  Song \n Title  ", "\tBand ");
    assert_eq!(
        (track.title.as_str(), track.artist.as_str()),
        ("Song Title", "Band")
    );
    assert_eq!(Track::new("Podcast", "Podcast").artist, "");
    assert_eq!(playing("Song", " ").card().unwrap().artist, None);
}

#[test]
fn runaway_text_is_cut_with_an_ellipsis_on_a_char_boundary() {
    let long = "é".repeat(MAX_CHARS + 10);
    let title = Track::new(&long, "").title;
    assert_eq!(title.chars().count(), MAX_CHARS + 1);
    assert!(title.ends_with('…'));
    let exact = "a".repeat(MAX_CHARS);
    assert_eq!(Track::new(&exact, "").title, exact);
}

#[test]
fn progress_runs_on_from_the_last_report_while_playing() {
    let t0 = Instant::now();
    let s = Duration::from_secs;
    let mut media = playing("Song", "Band");
    assert_eq!(media.progress(t0), None, "no timeline yet");
    assert!(media.apply(timeline(89, 200, t0)));
    let at = |secs| media.progress(t0 + s(secs)).unwrap().elapsed;
    assert_eq!(at(0), s(89));
    assert_eq!(at(10), s(99));
    assert_eq!(at(500), s(200), "never past the end");
    let p = media.progress(t0).unwrap();
    assert_eq!(p.remaining(), s(111));
    assert!((p.fraction() - 0.445).abs() < 1e-6);
}

#[test]
fn pausing_holds_the_position_even_when_the_app_reports_none() {
    let t0 = Instant::now();
    let s = Duration::from_secs;
    let mut media = playing("Song", "Band");
    media.apply(timeline(10, 200, t0));
    media.apply(playback_at(Status::Paused, t0 + s(5)));
    assert_eq!(media.progress(t0 + s(60)).unwrap().elapsed, s(15));
    // A report from before the pause is stale; one after it is taken.
    assert!(!media.apply(timeline(12, 200, t0 + s(2))));
    assert_eq!(media.progress(t0 + s(60)).unwrap().elapsed, s(15));
    media.apply(playback_at(Status::Playing, t0 + s(30)));
    assert_eq!(media.progress(t0 + s(40)).unwrap().elapsed, s(25));
    assert!(media.apply(timeline(50, 200, t0 + s(41))));
    assert_eq!(media.progress(t0 + s(41)).unwrap().elapsed, s(50));
}

#[test]
fn a_seek_shows_at_once_and_goes_back_if_the_app_refuses() {
    let t0 = Instant::now();
    let s = Duration::from_secs;
    let sought = |position, secs| {
        Event::Sought(Timeline {
            position: s(position),
            length: s(200),
            at: t0 + s(secs),
        })
    };
    let mut media = playing("Song", "Band");
    media.apply(timeline(10, 200, t0));
    let at = |media: &NowPlaying, secs| media.progress(t0 + s(secs)).unwrap().elapsed;

    assert!(media.apply(sought(100, 5)));
    assert_eq!(at(&media, 6), s(101));
    // The app's report from before it is stale; one after it stands, and is not undone.
    assert!(!media.apply(timeline(14, 200, t0 + s(4))));
    assert_eq!(at(&media, 6), s(101));
    media.apply(timeline(102, 200, t0 + s(7)));
    assert!(!media.apply(Event::SeekRefused));
    assert_eq!(at(&media, 7), s(102));

    media.apply(sought(50, 8));
    media.apply(sought(150, 9));
    assert!(media.apply(Event::SeekRefused));
    assert_eq!(at(&media, 10), s(105), "as if it had never been asked");
}

#[test]
fn no_progress_without_a_length_a_card_or_the_same_track() {
    let t0 = Instant::now();
    let mut media = playing("Radio", "");
    media.apply(timeline(0, 0, t0));
    assert_eq!(media.progress(t0), None, "a live stream has no length");
    media.apply(timeline(5, 100, t0));
    media.apply(Event::Track(Track::new("Next", "")));
    assert_eq!(media.progress(t0), None, "the old track's position");
    media.apply(timeline(5, 100, t0));
    media.apply(playback(Status::Idle));
    assert_eq!(media.progress(t0), None, "stopped");
}

#[test]
fn the_times_redraw_as_the_next_second_turns() {
    let progress = |ms| Progress {
        elapsed: Duration::from_millis(ms),
        length: Duration::from_secs(200),
    };
    let ms = Duration::from_millis;
    assert_eq!(progress(89_300).until_next_second(), ms(705));
    assert_eq!(progress(90_000).until_next_second(), ms(1005));
}

#[test]
fn clock_reads_like_a_player() {
    let s = Duration::from_secs;
    assert_eq!(clock(s(0)), "0:00");
    assert_eq!(clock(s(89)), "1:29");
    assert_eq!(clock(s(3729)), "1:02:09");
}
