use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use model::media::{Controls, Event as Media, Status, Timeline, Touch, Track};
use model::open_cause::OpenCause;
use model::pager::Page;

use super::*;

mod clipboard;
mod floats;
mod launcher;
mod transform;

/// breve and a clock of its own, moved by hand.
struct Desk {
    app: App,
    now: Instant,
    /// Every tick so far.
    ticks: usize,
    asks: Vec<Ask>,
}

const FRAME: Duration = Duration::from_micros(8_333);

impl Desk {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            app: App::new(now),
            now,
            ticks: 0,
            asks: Vec::new(),
        }
    }

    fn hear(&mut self, event: Event) {
        self.app.hear(event, self.now);
    }

    fn act(&mut self, act: Act) {
        self.app.act(act, self.now);
    }

    /// Let `time` pass, ticking only when breve asks to be.
    fn pass(&mut self, time: Duration) {
        let end = self.now + time;
        loop {
            self.ticks += 1;
            let pulse = self.app.tick(self.now);
            for ask in self.app.asks() {
                if ask == Ask::Peak {
                    self.app.hear(Event::Peak(0.5), self.now);
                }
                self.asks.push(ask);
            }
            let next = match pulse {
                Pulse::Frame => self.now + FRAME,
                Pulse::At(at) => at.max(self.now + Duration::from_micros(1)),
                Pulse::Rest => end,
            };
            if next >= end {
                self.now = end;
                return;
            }
            self.now = next;
        }
    }

    fn ms(&mut self, ms: u64) {
        self.pass(Duration::from_millis(ms));
    }

    fn look(&self) -> Look {
        self.app.notch.look()
    }

    fn play(&mut self) {
        let at = self.now;
        self.hear(Event::Media(Media::Track(Track::new(
            "Halcyon",
            "Nora Vale",
        ))));
        self.hear(Event::Media(Media::Playback {
            status: Status::Playing,
            controls: Controls {
                play_pause: true,
                next: true,
                previous: true,
                seek: true,
                ..Controls::default()
            },
            at,
        }));
        self.hear(Event::Media(Media::Timeline(Some(Timeline {
            position: Duration::from_secs(60),
            length: Duration::from_secs(200),
            at,
        }))));
    }
}

#[test]
fn at_rest_nothing_runs() {
    let mut desk = Desk::new();
    desk.pass(Duration::from_secs(3600));
    assert_eq!(desk.ticks, 1);
    desk.play();
    desk.ticks = 0;
    desk.pass(Duration::from_secs(600));
    assert_eq!(desk.ticks, 1, "a song plays on, unseen");
    assert!(desk.asks.is_empty());
}

#[test]
fn resting_on_the_edge_brings_a_line_down_and_leaving_takes_it_away() {
    let mut desk = Desk::new();
    desk.hear(Event::Edge(true));
    desk.ms(100);
    assert_eq!(desk.app.notch.mode(), Mode::Hidden, "only passing");
    desk.ms(800);
    let look = desk.look();
    assert_eq!((look.width, look.height, look.line), (200.0, 32.0, 1.0));
    desk.hear(Event::Over(false));
    desk.ms(300);
    assert_eq!(desk.app.notch.mode(), Mode::Drop);
    desk.ms(1000);
    assert_eq!(desk.look().height, 0.0);
}

#[test]
fn a_sweep_across_the_edge_shows_nothing() {
    let mut desk = Desk::new();
    desk.hear(Event::Edge(true));
    desk.ms(100);
    desk.hear(Event::Edge(false));
    desk.ms(1000);
    assert_eq!(desk.app.notch.on_screen(), Mode::Hidden);
}

#[test]
fn it_opens_past_its_size_and_settles_on_it() {
    let mut desk = Desk::new();
    desk.act(Act::Open(OpenCause::Opened));
    let mut tallest: f32 = 0.0;
    for _ in 0..120 {
        desk.pass(FRAME);
        tallest = tallest.max(desk.look().height);
    }
    let (w, h) = layout::OPEN;
    assert!((1.05..1.2).contains(&(tallest / h)), "reached {tallest}");
    desk.ms(500);
    let look = desk.look();
    assert_eq!((look.width, look.height, look.strip), (w, h, layout::STRIP));
    assert_eq!((look.page, look.lift), (1.0, 0.0));
}

#[test]
fn closed_it_slides_out_whole() {
    let mut desk = Desk::new();
    desk.act(Act::Open(OpenCause::Opened));
    desk.ms(1000);
    desk.act(Act::Close);
    desk.ms(100);
    let look = desk.look();
    assert_eq!((look.height, look.page), (layout::OPEN.1, 1.0));
    assert!(look.lift > 20.0);
    assert_eq!(desk.app.notch.on_screen(), Mode::Open);
    desk.ms(150);
    assert_eq!(desk.app.notch.on_screen(), Mode::Hidden);
    desk.ticks = 0;
    desk.pass(Duration::from_secs(60));
    assert!(desk.ticks < 5, "still ticking: {}", desk.ticks);
}

#[test]
fn opened_again_on_its_way_out_it_comes_back() {
    let mut desk = Desk::new();
    desk.act(Act::Open(OpenCause::Opened));
    desk.ms(1000);
    desk.act(Act::Close);
    desk.ms(100);
    desk.act(Act::Open(OpenCause::Opened));
    let mut shortest: f32 = layout::OPEN.1;
    for _ in 0..90 {
        desk.pass(FRAME);
        shortest = shortest.min(desk.look().height);
    }
    assert!(shortest > layout::OPEN.1 * 0.95, "folded to {shortest}");
    assert_eq!(desk.look().lift, 0.0);
}

#[test]
fn it_folds_once_the_pointer_has_gone_and_never_while_the_song_is_held() {
    let mut desk = Desk::new();
    desk.play();
    desk.act(Act::Open(OpenCause::Opened));
    desk.hear(Event::Over(true));
    desk.pass(Duration::from_secs(30));
    assert_eq!(desk.app.notch.mode(), Mode::Open, "looked at");
    desk.act(Act::Player(player::Act::Touch(Touch::Press(0.5))));
    desk.hear(Event::Over(false));
    desk.pass(Duration::from_secs(10));
    assert_eq!(desk.app.notch.mode(), Mode::Open, "held");
    desk.act(Act::Player(player::Act::Touch(Touch::LetGo)));
    desk.pass(Duration::from_secs(2));
    assert_eq!(desk.app.notch.mode(), Mode::Hidden);
    assert!(desk.asks.contains(&Ask::Seek(Duration::from_secs(100))));
}

#[test]
fn a_change_drops_a_line_and_takes_it_back() {
    let mut desk = Desk::new();
    desk.hear(Event::Volume {
        level: 0.4,
        muted: false,
    });
    desk.ms(600);
    let look = desk.look();
    assert_eq!((look.width, look.height), (280.0, 32.0));
    desk.ms(1500);
    assert_eq!(desk.app.notch.on_screen(), Mode::Hidden);
}

#[test]
fn a_change_as_the_open_notch_leaves_drops_down_after_it() {
    let mut desk = Desk::new();
    desk.act(Act::Open(OpenCause::Opened));
    desk.ms(1000);
    desk.act(Act::Close);
    desk.ms(50);
    desk.hear(Event::Volume {
        level: 0.4,
        muted: false,
    });
    desk.ms(50);
    assert_eq!(desk.look().line, 0.0, "the open notch is still leaving");
    desk.ms(700);
    assert_eq!((desk.look().height, desk.look().line), (32.0, 1.0));
}

#[test]
fn a_drop_lands_on_the_ledge_and_is_kept() {
    let mut desk = Desk::new();
    desk.hear(Event::Drag(true));
    desk.pass(Duration::from_secs(20));
    assert_eq!(desk.app.notch.mode(), Mode::Open, "waits for the drag");
    let file = PathBuf::from("/home/me/plan.pdf");
    desk.hear(Event::Dropped(vec![file.clone()]));
    desk.ms(500);
    assert_eq!(desk.app.notch.page(), Page::Ledge);
    assert!(desk.asks.contains(&Ask::Stat(vec![file])));
    assert!(
        desk.asks
            .contains(&Ask::SaveLedge("/home/me/plan.pdf\n".into()))
    );
    desk.pass(Duration::from_secs(5));
    assert_eq!(desk.app.notch.mode(), Mode::Hidden);
    assert_eq!(desk.app.ledge.ledge.len(), 1);
}

#[test]
fn a_drag_that_goes_elsewhere_folds_the_notch_it_opened() {
    let mut desk = Desk::new();
    desk.hear(Event::Drag(true));
    desk.ms(500);
    desk.hear(Event::Drag(false));
    desk.ms(400);
    assert_eq!(desk.app.notch.on_screen(), Mode::Hidden);
}

#[test]
fn a_focus_timer_keeps_a_line_about_itself_and_chimes() {
    let mut desk = Desk::new();
    desk.act(Act::Kit(kits::Act::PlayPause));
    desk.pass(Duration::from_secs(5));
    assert!(desk.look().width >= 280.0, "says so for a moment");
    desk.pass(Duration::from_secs(25 * 60));
    assert!(desk.asks.contains(&Ask::Chime));
}

#[test]
fn a_page_turns_by_a_swipe_and_only_while_open() {
    let mut desk = Desk::new();
    desk.act(Act::Swipe { dx: -60.0, dy: 0.0 });
    assert_eq!(desk.app.notch.page(), Page::Home);
    desk.act(Act::Open(OpenCause::Opened));
    desk.ms(1000);
    desk.act(Act::Swipe { dx: -60.0, dy: 0.0 });
    assert_eq!(desk.app.notch.page(), Page::Ledge);
    desk.ms(1500);
    assert_eq!((desk.look().width, desk.look().height), layout::LEDGE);
}
