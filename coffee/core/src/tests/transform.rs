use model::transform::Action;
use model::transform_card::Made;

use super::*;
use crate::transform::{Act as On, Choice, Clip, End, Event as Said, Field, Row, STAGE, Status};

impl Desk {
    fn turn(&mut self, act: On) {
        self.act(Act::Transform(act));
    }

    fn said(&mut self, said: Said) {
        self.hear(Event::Transform(said));
    }

    /// Transform, open with these files and come to rest.
    fn transform(files: &[&str]) -> Self {
        let mut desk = Self::new();
        desk.hear(Event::Dropped(files.iter().map(PathBuf::from).collect()));
        let sizes = files
            .iter()
            .map(|file| (file.into(), false, Some(3_000_000)));
        desk.hear(Event::Stat(sizes.collect()));
        desk.act(Act::Ledge(ledge::Act::Transform));
        desk.ms(1500);
        desk
    }

    fn panel(&self) -> crate::transform::Look {
        self.app.transform.look().unwrap()
    }
}

fn made(name: &str) -> Made {
    Made {
        bytes: Some((3_000_000, 811_000)),
        sides: (None, None),
        name: name.into(),
        renamed: 0,
    }
}

#[test]
fn it_opens_on_the_first_action_that_suits_the_files() {
    let desk = Desk::transform(&["/a.jpg", "/b.png"]);
    assert_eq!(desk.app.transform.action, Some(Action::Compress));
    assert!(desk.asks.contains(&Ask::Keys(Keys::Corner)));
    let other = Desk::transform(&["/notes.txt"]);
    assert_eq!(other.app.transform.action, Some(Action::Zip));
}

#[test]
fn no_choice_moves_its_top_or_runs_off_its_stage() {
    for files in [
        &["/a.jpg"][..],
        &["/a.mp4"],
        &["/a.pdf", "/b.pdf"],
        &["/a.txt"],
        &["/a.mp3"],
    ] {
        let mut desk = Desk::transform(files);
        let top = desk.panel().body.top;
        for action in model::transform::actions(&desk.app.transform.kinds()) {
            desk.turn(On::Pick(action));
            desk.ms(1200);
            let body = desk.panel().body;
            assert!((body.top - top).abs() < 0.6, "{action:?}");
            assert!(body.top + body.height < STAGE.1 + 0.6, "{action:?}");
        }
    }
}

#[test]
fn at_rest_it_costs_nothing() {
    let mut desk = Desk::transform(&["/a.jpg"]);
    // The notch its file was dropped on goes meanwhile.
    desk.pass(Duration::from_secs(30));
    desk.ticks = 0;
    desk.pass(Duration::from_secs(600));
    assert_eq!(desk.ticks, 1);
}

#[test]
fn options_are_kept_from_one_action_to_the_next() {
    let mut desk = Desk::transform(&["/a.jpg"]);
    desk.turn(On::List(Some(Choice::ImageFormat)));
    desk.turn(On::Choose(Choice::ImageFormat, 4));
    assert_eq!(desk.app.transform.list, None);
    desk.turn(On::Pick(Action::Rotate));
    desk.turn(On::Pick(Action::Compress));
    let transform = &desk.app.transform;
    assert_eq!(
        transform
            .options
            .chosen(Choice::ImageFormat, transform.kind()),
        4
    );
}

#[test]
fn a_name_that_cannot_be_used_is_said_and_not_run() {
    let mut desk = Desk::transform(&["/trip.jpg"]);
    desk.turn(On::Pick(Action::Rename));
    assert_eq!(desk.app.transform.options.typed(Field::Rename), "trip");
    desk.turn(On::Type(Field::Rename, "a/b".into()));
    assert!(!desk.app.transform.button().1);
    let said = desk.app.transform.rows().pop();
    assert!(matches!(said, Some(Row::Note(why, _)) if why.contains("can't contain")));
    desk.turn(On::Run);
    assert!(!desk.app.transform.is_running());
}

#[test]
fn an_exact_size_needs_both_its_sides() {
    let mut desk = Desk::transform(&["/trip.jpg"]);
    desk.turn(On::Pick(Action::Resize));
    desk.turn(On::Choose(Choice::ResizeBy, 2));
    desk.turn(On::Type(Field::Width, "19a20".into()));
    assert!(!desk.app.transform.button().1);
    desk.turn(On::Type(Field::Height, "1080".into()));
    assert!(desk.app.transform.button().1);
    assert_eq!(desk.app.transform.options.typed(Field::Width), "1920");
}

#[test]
fn trimming_waits_for_the_clip_and_keeps_its_ends_apart() {
    let mut desk = Desk::transform(&["/film.mp4"]);
    desk.turn(On::Pick(Action::MakeGif));
    desk.ms(10);
    assert!(desk.asks.contains(&Ask::Clip("/film.mp4".into())));
    assert!(!desk.app.transform.button().1);
    desk.said(Said::Clip(Clip {
        path: "/film.mp4".into(),
        seconds: 100.0,
        frames: Vec::new(),
    }));
    assert_eq!(desk.app.transform.options.range, (0.0, 0.3), "cut to fit");
    assert!(desk.app.transform.button().1);
    desk.turn(On::Range(End::Finish, 0.4));
    assert!(!desk.app.transform.button().1, "too long for a GIF");
    desk.turn(On::Range(End::Finish, 0.2));
    assert!(desk.app.transform.button().1);
    desk.turn(On::Range(End::Start, 0.9));
    let (from, to) = desk.app.transform.options.range;
    assert!(from < to);
}

#[test]
fn a_run_shows_its_cards_and_leaves_what_it_made_on_the_ledge() {
    let mut desk = Desk::transform(&["/a.jpg", "/b.jpg"]);
    desk.turn(On::Run);
    desk.ms(10);
    assert!(
        desk.app.transform.look().is_none(),
        "the panel stands aside"
    );
    assert!(
        desk.asks
            .iter()
            .any(|ask| matches!(ask, Ask::Run(job) if job.files.len() == 2))
    );
    desk.said(Said::Step(0, 0.5, None));
    desk.said(Said::Made(
        0,
        made("a (compressed).jpg"),
        "/a (compressed).jpg".into(),
    ));
    desk.said(Said::Made(
        1,
        made("b (compressed).jpg"),
        "/b (compressed).jpg".into(),
    ));
    desk.said(Said::Finished(vec![
        "/a (compressed).jpg".into(),
        "/b (compressed).jpg".into(),
    ]));
    assert_eq!(desk.app.ledge.ledge.len(), 4);
    desk.ms(5900);
    assert!(desk.app.transform.is_seen());
    desk.ticks = 0;
    desk.turn(On::Hover(true));
    desk.pass(Duration::from_secs(60));
    assert!(desk.app.transform.is_seen(), "they stay under the pointer");
    assert_eq!(desk.ticks, 1);
    desk.turn(On::Hover(false));
    desk.ms(6300);
    assert!(!desk.app.transform.is_seen());
}

#[test]
fn a_run_that_fails_brings_the_panel_back_with_the_reason() {
    let mut desk = Desk::transform(&["/a.jpg"]);
    desk.turn(On::Run);
    desk.ms(300);
    desk.said(Said::Ended(Some("The disk is full".into())));
    desk.ms(1500);
    assert!(desk.panel().shown > 0.99);
    assert_eq!(
        desk.app.transform.problem.as_deref(),
        Some("The disk is full")
    );
    desk.turn(On::Pick(Action::Rotate));
    assert_eq!(desk.app.transform.problem, None);
}

#[test]
fn stopping_asks_the_system_and_waits_for_its_word() {
    let mut desk = Desk::transform(&["/a.jpg"]);
    desk.turn(On::Run);
    desk.turn(On::Stop);
    desk.ms(10);
    assert!(desk.asks.contains(&Ask::StopRun));
    assert!(matches!(
        desk.app.transform.cards.as_ref().and_then(|cards| cards.showing().next()),
        Some((0, card)) if card.status == Status::Waiting
    ));
    desk.said(Said::Ended(None));
    desk.ms(1500);
    assert!(desk.app.transform.look().is_some());
}

#[test]
fn escape_puts_a_list_away_before_the_panel() {
    let mut desk = Desk::transform(&["/a.jpg"]);
    desk.turn(On::List(Some(Choice::ImageFormat)));
    desk.turn(On::Close);
    desk.ms(600);
    assert!(desk.app.transform.look().is_some());
    desk.turn(On::Close);
    desk.ms(900);
    assert!(!desk.app.transform.is_seen());
    assert!(desk.asks.contains(&Ask::Keys(Keys::None)));
}
