//! breve with its pixels and its operating system taken out.
//!
//! Everything breve does is one loop. The system reports an [`Event`], the person does an [`Act`],
//! time passes ([`App::tick`]), and out come the [`Ask`]s the system has to carry out and a state the
//! views draw. Nothing in here reads a clock, starts a timer or a thread, or knows what platform it
//! is on: time comes in as an argument, and the one thing it asks for back is when to be ticked next
//! ([`Pulse`]). So any moment of breve's can be reached in a test, and at rest it costs nothing.

pub mod clipboard;
pub mod clock;
pub mod float;
pub mod floating;
pub mod kits;
pub mod launcher;
pub mod layout;
pub mod ledge;
pub mod notch;
pub mod panel;
pub mod player;
pub mod settings;
pub mod sheet;
pub mod stash;
pub mod status;
pub mod transform;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use jiff::Zoned;
use model::clip_batch::Batch;
use model::glance::{Glance, Key};
use model::hud::{Lock, Power};
use model::launcher::Launch;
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
    Launcher(launcher::Event),
    Clipboard(clipboard::Event),
    Transform(transform::Event),
    Stash(stash::Event),
    /// What time it is: once as breve starts, and again when that jumps.
    Time(Zoned),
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
    Launcher(launcher::Act),
    Clipboard(clipboard::Act),
    Transform(transform::Act),
    Stash(stash::Act),
    Floating(floating::Act),
    Set(settings::Setting, bool),
    Section(settings::Section),
}

/// What breve wants the system to do. The host carries each out on a thread of its own if it takes
/// any time, and answers, where there is an answer, with an [`Event`].
#[derive(Debug, PartialEq)]
pub enum Ask {
    Media(player::Press),
    Seek(Duration),
    Peak,
    Stat(Vec<PathBuf>),
    OpenPath(PathBuf),
    ShowInFolder(PathBuf),
    DragOut(Vec<PathBuf>),
    Zip(Vec<PathBuf>),
    /// Turn these files into something else, telling how it goes with [`transform::Event`]s.
    Run(transform::Job),
    /// Stop that, and leave nothing of it.
    StopRun,
    /// Have files picked in the system's own window for it.
    PickFiles,
    /// How long this video or sound is, and a few moments of it.
    Clip(PathBuf),
    /// Give this file another name, in the folder it is in.
    Rename(PathBuf, String),
    /// Keep the ledge, as [`model::ledge::serialize`] writes it.
    SaveLedge(String),
    SaveStash(String),
    SaveSetting(settings::Setting, bool),
    Chime,
    KeepAwake(bool),
    /// Take a reading for the stats kit.
    Sample,
    /// Who of breve has the keyboard now.
    Keys(Keys),
    /// List the apps and the commands.
    Entries,
    /// The icons of these apps.
    Icons(Vec<String>),
    /// Fetch what a dollar is worth in each currency.
    Rates,
    FindFiles(String),
    Launch(String, Launch),
    /// A command that is the system's to carry out.
    Command(String),
    CopyText(String),
    CopyFiles(Vec<PathBuf>),
    Keep(launcher::Keep, String),
    /// Put these on the clipboard one after another, pasting each into the app that was in front.
    Paste(Vec<Batch>),
    Copy(Vec<Batch>),
    Store(clipboard::Store),
    ClipPictures(Vec<clipboard::Of>),
}

/// What of breve is typed into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keys {
    #[default]
    None,
    /// A palette, which has every key until it goes.
    Palette,
    /// What stands in the corner, which has them while it is the one in front.
    Corner,
    /// The stash, while a file in it is renamed.
    Stash,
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

/// What something that happens is given: when it is, and where what it asks for goes.
pub(crate) struct Turn<'a> {
    pub now: Instant,
    pub clock: &'a clock::Clock,
    pub asks: &'a mut Vec<Ask>,
}

/// A [`Turn`] out of an [`App`]'s own fields, which leaves the rest of it to be lent.
macro_rules! turn {
    ($app:ident, $now:expr) => {
        Turn {
            now: $now,
            clock: &$app.clock,
            asks: &mut $app.asks,
        }
    };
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
    pub launcher: launcher::Launcher,
    pub clipboard: clipboard::Clipboard,
    pub transform: transform::Transform,
    pub stash: stash::Stash,
    pub floating: floating::Floating,
    pub clock: clock::Clock,
    now: Instant,
    /// When the last moving frame was, while anything moves.
    frame: Option<Instant>,
    /// Who was last said to have the keyboard.
    keys: Keys,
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
            launcher: launcher::Launcher::default(),
            clipboard: clipboard::Clipboard::default(),
            transform: transform::Transform::default(),
            stash: stash::Stash::default(),
            floating: floating::Floating::default(),
            keys: Keys::None,
            clock: clock::Clock::default(),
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
            Event::Stat(answers) => {
                self.transform.stat(&answers);
                self.stash.stat(&answers);
                self.ledge.stat(answers);
            }
            Event::Thumbnail(path, picture) => {
                self.transform.pictured(&path, &picture);
                self.stash.pictured(&path, &picture);
                self.ledge.picture(path, picture);
            }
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
            Event::Launcher(event) => self.launcher.hear(event, &mut turn!(self, now)),
            Event::Clipboard(event) => self.clipboard.hear(event, &mut turn!(self, now)),
            Event::Transform(event) => {
                let made = self.transform.hear(event, &mut turn!(self, now));
                self.ledge.park(made, self.ledge_shows(), &mut self.asks);
            }
            Event::Stash(event) => self.stash.hear(event, &mut turn!(self, now)),
            Event::Time(time) => self.clock.set(time, now),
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
            Act::Ledge(ledge::Act::Transform) => {
                let files = self.ledge.files();
                self.transform.open(files, &mut turn!(self, now));
            }
            Act::Ledge(ledge::Act::Stash) => {
                let files = self.ledge.give(&mut self.asks);
                self.stash.take(files, &mut self.asks);
            }
            Act::Ledge(act) => {
                if let ledge::Act::TookOut(paths) = &act {
                    self.stash.took_out(paths, &mut self.asks);
                }
                if let Some(step) = self.ledge.act(act, now, &mut self.asks) {
                    self.step(step);
                }
            }
            Act::Kit(act) => self.kits.act(act, now, &mut self.asks),
            Act::Launcher(act) => {
                if let Some(command) = self.launcher.act(act, &mut turn!(self, now)) {
                    self.command(command, now);
                }
            }
            Act::Clipboard(act) => self.clipboard.act(act, &mut turn!(self, now)),
            Act::Transform(act) => self.transform.act(act, &mut turn!(self, now)),
            Act::Stash(act) => {
                if let Some(files) = self.stash.act(act, &mut turn!(self, now)) {
                    self.transform.open(files, &mut turn!(self, now));
                }
            }
            Act::Floating(act) => self.floating.act(act, now, &mut self.asks),
            Act::Set(setting, on) => self.settings.set(setting, on, &mut self.asks),
            Act::Section(section) => self.settings.section = section,
        }
    }

    /// Run a command by the name the launcher lists it under. What isn't breve's own is the system's.
    fn command(&mut self, id: String, now: Instant) {
        match id.as_str() {
            "breve:open ledge" => self.open_at(Page::Ledge, now),
            "breve:open settings" => self.open_at(Page::Settings, now),
            "breve:clear-ledge" => self.act(Act::Ledge(ledge::Act::Clear), now),
            "breve:clipboard" => self.act(Act::Clipboard(clipboard::Act::Toggle), now),
            "breve:stash" if self.stash.files.is_empty() => {}
            "breve:stash" => self.act(Act::Stash(stash::Act::Toggle), now),
            "breve:clear-clipboard" => self.clipboard.clear(&mut turn!(self, now)),
            _ => self.asks.push(Ask::Command(id)),
        }
    }

    fn open_at(&mut self, page: Page, now: Instant) {
        self.open(OpenCause::Opened, now);
        self.turn(page);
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
        let home = self.shows(Page::Home) || self.floating.shows_time();
        let heard = self.shows(Page::Home)
            || self.notch.on_screen() == Mode::Drop
            || self.floating.is_heard();
        let player = self.player.tick(now, dt, home, heard, &mut self.asks);
        let kits = (self.kits).tick(now, dt, self.shows(Page::Kits), &mut self.asks);
        for (key, glance) in self.kits.news() {
            self.status.glances.set(key, glance, now);
        }
        let live = self.kits.live();
        let status = self.status.tick(now, live);

        self.notch
            .hold(self.player.seek.is_held() || self.floating.is_pulled());
        self.notch.fit(
            layout::page(self.notch.page(), &self.kits, self.ledge.ledge.len()),
            self.status.size(),
        );
        let notch = self.notch.tick(now, dt);
        let launcher = self.launcher.tick(dt);
        let clipboard = self.clipboard.tick(dt, &mut turn!(self, now));
        let transform = self.transform.tick(now, dt);
        let moving = [
            player,
            kits,
            status,
            notch,
            launcher,
            clipboard,
            transform,
            self.stash.tick(now, dt),
            self.floating.tick(dt),
            self.ledge.tick(dt, open),
        ]
        .into_iter()
        .fold(Pulse::Rest, Pulse::and);

        let keys = self.typed_into();
        if keys != self.keys {
            self.keys = keys;
            self.asks.push(Ask::Keys(keys));
        }
        self.frame = (moving == Pulse::Frame).then_some(now);
        moving
    }

    fn typed_into(&self) -> Keys {
        if self.launcher.sheet.is_open() || self.clipboard.sheet.is_open() {
            Keys::Palette
        } else if self.stash.rename.is_some() {
            Keys::Stash
        } else if self.transform.has_keys() {
            Keys::Corner
        } else {
            Keys::None
        }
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
