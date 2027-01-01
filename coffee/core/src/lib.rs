//! breve with its pixels and its operating system taken out.
//!
//! Everything breve does is one loop. The system reports an [`Event`], the person does an [`Act`],
//! time passes ([`App::tick`]), and out come the [`Ask`]s the system has to carry out and a state the
//! views draw. Nothing in here reads a clock, starts a timer or a thread, or knows what platform it
//! is on: time comes in as an argument, and the one thing it asks for back is when to be ticked next
//! ([`Pulse`]). So any moment of breve's can be reached in a test, and at rest it costs nothing.

pub mod kits;
pub mod layout;
pub mod ledge;
pub mod notch;
pub mod player;
pub mod settings;
pub mod status;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use model::glance::{Glance, Key};
use model::hud::{Lock, Power};
use model::media;
use model::open_cause::OpenCause;
use model::pager::{Page, Step};

pub use notch::{Look, Mode};
pub use player::Picture;

/// What the system tells breve.
#[derive(Clone, Debug)]
pub enum Event {
    /// The pointer came to rest on, or left, the screen's top edge above a hidden notch.
    Edge(bool),
    /// The pointer is over the notch, or no longer is. The host answers for this being true: nothing
    /// here waits for a "leave" that never came.
    Over(bool),
    /// A drag from another app is over the notch, or has gone or been refused.
    Drag(bool),
    Dropped(Vec<PathBuf>),
    /// What was asked with [`Ask::Stat`]: the path, whether it is a folder, and a file's size.
    Stat(Vec<(PathBuf, bool, Option<u64>)>),
    /// A picture of a file asked for with [`Ask::Stat`].
    Thumbnail(PathBuf, Picture),
    Media(media::Event),
    Art(Option<Picture>),
    /// How loud the output is now, 0 to 1: the answer to [`Ask::Peak`].
    Peak(f32),
    Volume {
        level: f32,
        muted: bool,
    },
    Brightness(f32),
    Power(Power),
    Lock(Lock),
    Glance(Key, Glance),
    GlanceOver(Key),
    Kit(kits::Event),
}

/// What the person does on one of breve's own surfaces.
#[derive(Clone, Debug)]
pub enum Act {
    Open(OpenCause),
    Close,
    Turn(Page),
    /// A sideways swipe over the notch.
    Swipe {
        dx: f32,
        dy: f32,
    },
    Player(player::Act),
    Ledge(ledge::Act),
    Kit(kits::Act),
    Set(settings::Setting, bool),
    Section(settings::Section),
}

/// What breve wants the system to do. The host carries each out on a thread of its own if it takes
/// any time, and answers, where there is an answer, with an [`Event`].
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Media(player::Press),
    Seek(Duration),
    Peak,
    Stat(Vec<PathBuf>),
    OpenPath(PathBuf),
    ShowInFolder(PathBuf),
    DragOut(Vec<PathBuf>),
    Zip(Vec<PathBuf>),
    Transform(Vec<PathBuf>),
    Stash(Vec<PathBuf>),
    /// Keep the ledge, as [`model::ledge::serialize`] writes it.
    SaveLedge(String),
    SaveSetting(settings::Setting, bool),
    Chime,
    KeepAwake(bool),
    /// Take a reading for the stats kit.
    Sample,
}

/// When [`App::tick`] has to run next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pulse {
    /// At the display's next frame: something is moving.
    Frame,
    /// At this moment, and not before.
    At(Instant),
    /// When something happens.
    Rest,
}

/// The first of two moments.
pub(crate) fn sooner(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// How long the first frame of a motion is taken to be.
const FIRST_FRAME: f32 = 1.0 / 120.0;

pub struct App {
    pub notch: notch::Notch,
    pub player: player::Player,
    pub ledge: ledge::Shelf,
    pub status: status::Status,
    pub kits: kits::Kits,
    pub settings: settings::Settings,
    now: Instant,
    /// When the last moving frame was, while anything moves.
    frame: Option<Instant>,
    asks: Vec<Ask>,
}

impl App {
    pub fn new(now: Instant) -> Self {
        Self {
            notch: notch::Notch::default(),
            player: player::Player::default(),
            ledge: ledge::Shelf::default(),
            status: status::Status::default(),
            kits: kits::Kits::default(),
            settings: settings::Settings::default(),
            now,
            frame: None,
            asks: Vec::new(),
        }
    }

    /// The moment of the last tick, which is what the views draw.
    pub fn now(&self) -> Instant {
        self.now
    }

    /// What the system has to do since this was last called.
    pub fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }

    pub fn hear(&mut self, event: Event, now: Instant) {
        match event {
            Event::Edge(at) => self.notch.edge(at, now),
            Event::Over(over) => self.notch.over(over, now),
            Event::Drag(true) => self.open(OpenCause::Drag, now),
            Event::Drag(false) => self.notch.drag_gone(now),
            Event::Dropped(paths) => {
                self.ledge.park(paths, self.ledge_shows(), &mut self.asks);
                self.open(OpenCause::Dropped, now);
            }
            Event::Stat(answers) => self.ledge.stat(answers),
            Event::Thumbnail(path, picture) => self.ledge.picture(path, picture),
            Event::Media(event) => self.player.hear(event),
            Event::Art(art) => self.player.art = art,
            Event::Peak(level) => self.player.peak(level),
            Event::Volume { level, muted } => self.status.volume(level, muted, now),
            Event::Brightness(level) => self.status.brightness(level, now),
            Event::Power(power) => self.status.power(power, now),
            Event::Lock(lock) => self.status.lock(lock, now),
            Event::Glance(key, glance) => self.status.glances.set(key, glance, now),
            Event::GlanceOver(key) => self.status.glances.remove(&key, now),
            Event::Kit(event) => self.kits.hear(event, now),
        }
    }

    pub fn act(&mut self, act: Act, now: Instant) {
        match act {
            Act::Open(cause) => self.open(cause, now),
            Act::Close => self.notch.fold(now),
            Act::Turn(page) => self.turn(page),
            Act::Swipe { dx, dy } => {
                if let Some(step) = self.notch.swipe(dx, dy, now) {
                    self.step(step);
                }
            }
            Act::Player(act) => self.player.act(act, now, &mut self.asks),
            Act::Ledge(act) => {
                if let Some(step) = self.ledge.act(act, now, &mut self.asks) {
                    self.step(step);
                }
            }
            Act::Kit(act) => self.kits.act(act, now, &mut self.asks),
            Act::Set(setting, on) => self.settings.set(setting, on, &mut self.asks),
            Act::Section(section) => self.settings.section = section,
        }
    }

    fn open(&mut self, cause: OpenCause, now: Instant) {
        if self.notch.mode() != Mode::Open {
            self.ledge.ledge.deselect();
        }
        self.notch.open(cause, now);
        self.turned_to(self.notch.page());
    }

    fn turn(&mut self, page: Page) {
        if self.notch.turn(page) {
            self.turned_to(page);
        }
    }

    fn step(&mut self, step: Step) {
        if let Some(page) = self.notch.page().step(step) {
            self.turn(page);
        }
    }

    fn turned_to(&mut self, page: Page) {
        if page == Page::Kits {
            self.kits.shown();
        }
    }

    /// The open notch shows the ledge.
    fn ledge_shows(&self) -> bool {
        self.shows(Page::Ledge)
    }

    fn shows(&self, page: Page) -> bool {
        self.notch.on_screen() == Mode::Open && self.notch.page() == page
    }

    /// Bring everything to `now`, and say when to do it again.
    pub fn tick(&mut self, now: Instant) -> Pulse {
        let dt = (self.frame).map_or(FIRST_FRAME, |last| (now - last).as_secs_f32());
        self.now = now;

        let open = self.notch.on_screen() == Mode::Open;
        let home = self.shows(Page::Home);
        let heard = home || self.notch.on_screen() == Mode::Drop;
        let player = self.player.tick(now, dt, home, heard, &mut self.asks);
        let kits = (self.kits).tick(now, dt, self.shows(Page::Kits), &mut self.asks);
        for (key, glance) in self.kits.news() {
            self.status.glances.set(key, glance, now);
        }
        let live = self.kits.live();
        let status = self.status.tick(now, live);

        self.notch.hold(self.player.seek.is_held());
        self.notch.fit(
            layout::page(self.notch.page(), &self.kits, self.ledge.ledge.len()),
            self.status.size(),
        );
        let notch = self.notch.tick(now, dt);
        let moving = [player, kits, status, notch, self.ledge.tick(dt, open)]
            .into_iter()
            .fold(Pulse::Rest, Pulse::and);

        self.frame = (moving == Pulse::Frame).then_some(now);
        moving
    }
}

impl Pulse {
    /// Whichever of the two comes first.
    pub(crate) fn and(self, other: Pulse) -> Pulse {
        match (self, other) {
            (Pulse::Frame, _) | (_, Pulse::Frame) => Pulse::Frame,
            (Pulse::At(a), Pulse::At(b)) => Pulse::At(a.min(b)),
            (Pulse::At(at), Pulse::Rest) | (Pulse::Rest, Pulse::At(at)) => Pulse::At(at),
            (Pulse::Rest, Pulse::Rest) => Pulse::Rest,
        }
    }

    pub(crate) fn new(moving: bool, next: Option<Instant>) -> Pulse {
        match (moving, next) {
            (true, _) => Pulse::Frame,
            (false, Some(at)) => Pulse::At(at),
            (false, None) => Pulse::Rest,
        }
    }
}

#[cfg(test)]
mod tests;
