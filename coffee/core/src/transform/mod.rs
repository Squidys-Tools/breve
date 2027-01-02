//! Transform: a panel in the screen's corner that turns files into something else, and the cards that show it at work.
//! What suits which files is `model::transform`; the work is the system's, asked for with [`Ask::Run`].

mod cards;
mod options;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use model::rise::{Body, Holds, ROOM, Rise, SIDE};
use model::transform::{Action, Kind, actions};
use model::transform_card::Made;

use crate::{Ask, Keys, Picture, Pulse, Turn};

pub use cards::{Card, Cards, Status};
pub use options::{Choice, Control, End, Field, Options, Row, labels, name};

pub const WIDTH: f32 = 384.0;
/// The most the panel is meant to take, in a stage with clear room around it.
const TALLEST: f32 = 680.0;
pub const STAGE: (f32, f32) = (WIDTH + 2.0 * SIDE, ROOM + TALLEST);

/// How its parts are laid out, top to bottom.
pub const PAD: f32 = 14.0;
pub const GAP: f32 = 12.0;
pub const HEADER: f32 = 36.0;
pub const FILES: f32 = 80.0;
/// A tile of the grid, and the gap between two rows of them.
pub const TILE: (f32, f32) = (80.0, 64.0);
pub const TILES: usize = 4;
pub const TILE_GAP: f32 = 10.0;
pub const OPTION: f32 = 30.0;
pub const OPTION_GAP: f32 = 4.0;
pub const OPTION_PAD: f32 = 8.0;
pub const NOTE: f32 = 16.0;
/// The clip's frames, and the times under them.
pub const STRIP: f32 = 44.0;
pub const TIMES: f32 = 20.0;
pub const BUTTON: f32 = 36.0;
/// What went wrong, in two lines at most.
pub const PROBLEM: f32 = 32.0;

/// What a file is, once the system has looked.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub path: PathBuf,
    pub kind: Kind,
    pub bytes: u64,
}

/// A clip whose part is being chosen.
#[derive(Clone, Debug)]
pub struct Clip {
    pub path: PathBuf,
    pub seconds: f32,
    /// A few moments of it in order. A sound has none.
    pub frames: Vec<Picture>,
}

/// Everything the system needs to know to do the work.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub action: Action,
    pub files: Vec<PathBuf>,
    pub options: Options,
}

#[derive(Clone, Debug)]
pub enum Event {
    /// More files were picked in the system's own window for it.
    Picked(Vec<PathBuf>),
    Clip(Clip),
    /// File `at` of the run is this far, and is busy with something other than the action itself, as while a tool is
    /// fetched.
    Step(usize, f32, Option<String>),
    /// What the run made of file `at`.
    Made(usize, Made, PathBuf),
    /// It is over, and this is what goes on the ledge.
    Finished(Vec<PathBuf>),
    /// It is over with nothing made, for this reason, or because it was stopped.
    Ended(Option<String>),
}

#[derive(Clone, Debug)]
pub enum Act {
    Close,
    Remove(usize),
    /// Ask for more files.
    Add,
    Pick(Action),
    Choose(Choice, usize),
    /// Open the list of a choice, or put it away.
    List(Option<Choice>),
    Quality(f32),
    Range(End, f32),
    Type(Field, String),
    Run,
    Stop,
    /// The panel was dragged to this far from its corner.
    Drag(f32, f32),
    Hover(bool),
    Dismiss(usize),
    Copy(usize),
    OpenFile(usize),
}

pub struct Transform {
    pub files: Vec<File>,
    pub action: Option<Action>,
    pub options: Options,
    /// The choice whose list is open.
    pub list: Option<Choice>,
    pub problem: Option<String>,
    pub clip: Option<Clip>,
    pub cards: Option<Cards>,
    /// How far it was dragged from its corner.
    pub dragged: (f32, f32),
    pictures: HashMap<PathBuf, Picture>,
    /// How it comes and goes, while it is open.
    rise: Option<Rise>,
    /// The stage's own height down to the panel's top, which holds still as the panel changes.
    top: f32,
    /// A run is on, and the panel stands aside for its cards.
    aside: bool,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            action: None,
            options: Options::default(),
            list: None,
            problem: None,
            clip: None,
            cards: None,
            dragged: (0.0, 0.0),
            pictures: HashMap::new(),
            rise: None,
            top: 0.0,
            aside: false,
        }
    }
}

/// The panel as it is drawn this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Where it is on its stage.
    pub body: Body,
    /// How much of what it holds shows.
    pub shown: f32,
    /// The height it has, or had as it left.
    pub reach: f32,
}

impl Transform {
    /// There is something of it to draw.
    pub fn is_seen(&self) -> bool {
        self.rise.is_some() || self.cards.is_some()
    }

    /// The panel, unless its cards are up in its place.
    pub fn look(&self) -> Option<Look> {
        let rise = self.rise.filter(|_| !self.aside)?;
        let mut body = rise.body();
        body.top += self.top - ROOM;
        Some(Look {
            body,
            shown: rise.shown(),
            reach: rise.reach(),
        })
    }

    pub fn picture(&self, path: &PathBuf) -> Option<&Picture> {
        self.pictures.get(path)
    }

    pub fn pictures(&self) -> impl Iterator<Item = (&PathBuf, &Picture)> {
        self.pictures.iter()
    }

    pub fn kinds(&self) -> Vec<Kind> {
        self.files.iter().map(|file| file.kind).collect()
    }

    /// What the files together are treated as.
    pub fn kind(&self) -> Kind {
        self.files.first().map_or(Kind::Other, |file| file.kind)
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.files.iter().map(|file| file.path.clone()).collect()
    }

    pub fn rows(&self) -> Vec<Row> {
        (self.action).map_or(Vec::new(), |action| {
            self.options.rows(action, &self.paths(), self.kind())
        })
    }

    pub fn is_running(&self) -> bool {
        self.aside
    }

    /// The button's words, and whether it can be pressed.
    pub fn button(&self) -> (String, bool) {
        let Some(action) = self.action else {
            return (String::new(), false);
        };
        let count = self.files.len();
        let label = match action {
            Action::Rename if count > 1 => format!("Rename {count} files"),
            Action::CombinePdf => format!("Combine {count} into PDF"),
            action => action.label().into(),
        };
        let length = self.clip_of(action).map(|clip| clip.seconds);
        (label, self.options.ready(action, self.kind(), length))
    }

    /// The clip a part is taken of, once it is the one in the panel.
    pub fn clip_of(&self, action: Action) -> Option<&Clip> {
        let needed = matches!(action, Action::Trim | Action::MakeGif);
        let first = self.files.first().filter(|_| needed)?;
        self.clip.as_ref().filter(|clip| clip.path == first.path)
    }

    /// How tall the panel is with `action` chosen.
    fn height(&self, action: Option<Action>) -> f32 {
        let count = actions(&self.kinds()).len();
        let lines = count.div_ceil(TILES) as f32;
        let grid = lines * TILE.1 + (lines - 1.0).max(0.0) * TILE_GAP;
        let rows = action.map_or(Vec::new(), |action| {
            self.options.rows(action, &self.paths(), self.kind())
        });
        let heights = rows.iter().map(|row| match row {
            Row::Option(..) => OPTION,
            Row::Range => STRIP + TIMES,
            Row::Note(_, lines) => NOTE * f32::from(*lines),
        });
        let gaps = rows.len().saturating_sub(1) as f32 * OPTION_GAP;
        let options = heights.sum::<f32>() + gaps + 2.0 * OPTION_PAD;
        let problem = self.problem.as_ref().map_or(0.0, |_| PROBLEM + GAP);
        2.0 * PAD + HEADER + FILES + grid + options + problem + BUTTON + 4.0 * GAP
    }

    /// Open it with these files, or add them to those it has.
    pub(crate) fn open(&mut self, paths: Vec<PathBuf>, turn: &mut Turn) {
        if self.is_running() {
            return;
        }
        let leaving = self.rise.is_some_and(|rise| rise.is_leaving());
        if self.rise.is_none() || leaving {
            *self = Self {
                pictures: std::mem::take(&mut self.pictures),
                ..Self::default()
            };
        }
        let new: Vec<PathBuf> = (paths.into_iter())
            .filter(|path| !self.files.iter().any(|file| file.path == *path))
            .collect();
        if new.is_empty() {
            return;
        }
        self.files.extend(new.iter().map(|path| File {
            path: path.clone(),
            kind: Kind::of(path),
            bytes: 0,
        }));
        turn.asks.push(Ask::Stat(new));
        if self.rise.is_none() {
            self.rise = Some(Rise::new(WIDTH, TALLEST, Holds::Top));
            turn.asks.push(Ask::Keys(Keys::Corner));
        }
        self.changed(turn);
    }

    /// The files are other than they were.
    fn changed(&mut self, turn: &mut Turn) {
        let suited = actions(&self.kinds());
        if self.action.is_none_or(|action| !suited.contains(&action)) {
            self.action = suited.first().copied();
        }
        let files: Vec<_> = (self.files.iter())
            .map(|file| (file.path.clone(), file.kind))
            .collect();
        self.options.suit(&files);
        self.pictures
            .retain(|path, _| files.iter().any(|(file, _)| file == path));
        self.picked(turn);
    }

    /// Another action may be chosen, and a part of a clip needs to see the clip.
    fn picked(&mut self, turn: &mut Turn) {
        (self.problem, self.list) = (None, None);
        let wants = matches!(self.action, Some(Action::Trim | Action::MakeGif));
        if wants
            && let Some(first) = self.files.first()
            && self
                .clip
                .as_ref()
                .is_none_or(|clip| clip.path != first.path)
        {
            self.options.range = (0.0, 1.0);
            turn.asks.push(Ask::Clip(first.path.clone()));
        }
        self.fit_gif();
    }

    fn fit_gif(&mut self) {
        if self.action == Some(Action::MakeGif)
            && let Some(clip) = self.clip_of(Action::MakeGif)
        {
            self.options.range = self.options.gif_range(clip.seconds);
        }
    }

    pub(crate) fn hear(&mut self, event: Event, turn: &mut Turn) -> Vec<PathBuf> {
        match event {
            Event::Picked(paths) => self.open(paths, turn),
            Event::Clip(clip) => {
                self.clip = Some(clip);
                self.fit_gif();
            }
            Event::Step(at, done, label) => self.card(at, Status::Working(done, label)),
            Event::Made(at, made, path) => self.card(at, Status::Done(made, path)),
            Event::Finished(made) => {
                if let Some(cards) = &mut self.cards {
                    cards.finish(turn.now);
                }
                // The cards have it from here.
                (self.rise, self.aside) = (None, false);
                return made;
            }
            Event::Ended(problem) => {
                (self.cards, self.aside) = (None, false);
                let stopped = problem.is_none();
                self.problem = problem;
                if let Some(rise) = &mut self.rise {
                    rise.restart();
                }
                // Stopped by hand, it takes the keyboard back. A problem can come while you are elsewhere.
                if stopped {
                    turn.asks.push(Ask::Keys(Keys::Corner));
                }
            }
        }
        Vec::new()
    }

    fn card(&mut self, at: usize, status: Status) {
        if let Some(cards) = &mut self.cards {
            cards.status(at, status);
        }
    }

    pub(crate) fn stat(&mut self, answers: &[(PathBuf, bool, Option<u64>)]) {
        for file in &mut self.files {
            let found = answers.iter().find(|(path, ..)| *path == file.path);
            if let Some((.., Some(bytes))) = found {
                file.bytes = *bytes;
            }
        }
    }

    pub(crate) fn pictured(&mut self, path: &PathBuf, picture: &Picture) {
        if self.files.iter().any(|file| file.path == *path) {
            self.pictures.insert(path.clone(), picture.clone());
        }
    }

    pub(crate) fn act(&mut self, act: Act, turn: &mut Turn) {
        let editing = !self.is_running();
        if matches!(act, Act::Quality(_) | Act::Range(..) | Act::Type(..)) {
            self.list = None;
        }
        match act {
            Act::Close => self.close(turn),
            Act::Remove(at) if editing && self.files.len() > 1 && at < self.files.len() => {
                self.files.remove(at);
                self.changed(turn);
            }
            Act::Add if editing => turn.asks.push(Ask::PickFiles),
            Act::Pick(action) if editing => {
                self.action = Some(action);
                self.picked(turn);
            }
            Act::Choose(choice, at) if editing => {
                self.options.choose(choice, at);
                (self.list, self.problem) = (None, None);
            }
            Act::List(list) if editing => self.list = list.filter(|list| self.list != Some(*list)),
            Act::Quality(quality) if editing => self.options.quality = quality.clamp(0.1, 1.0),
            Act::Range(end, at) if editing => self.options.range_to(end, at),
            Act::Type(field, typed) if editing => self.options.type_in(field, typed),
            Act::Run if editing => self.run(turn),
            Act::Stop if self.is_running() => turn.asks.push(Ask::StopRun),
            // No further down or right than its corner, where its stage ends.
            Act::Drag(x, y) => self.dragged = (x.min(0.0), y.min(0.0)),
            Act::Hover(over) => {
                if let Some(cards) = &mut self.cards {
                    cards.hover(over, turn.now);
                }
            }
            Act::Dismiss(at) => {
                if let Some(cards) = &mut self.cards {
                    cards.dismiss(at);
                }
            }
            Act::Copy(at) => {
                let made = self.cards.as_mut().and_then(|cards| cards.copy(at));
                turn.asks
                    .extend(made.map(|path| Ask::CopyFiles(vec![path])));
            }
            Act::OpenFile(at) => {
                let file = self.cards.as_ref().and_then(|cards| cards.file(at));
                turn.asks.extend(file.map(Ask::OpenPath));
            }
            Act::Remove(_)
            | Act::Add
            | Act::Pick(_)
            | Act::Choose(..)
            | Act::List(_)
            | Act::Quality(_)
            | Act::Range(..)
            | Act::Type(..)
            | Act::Run
            | Act::Stop => {}
        }
    }

    fn close(&mut self, turn: &mut Turn) {
        if self.is_running() {
            turn.asks.push(Ask::StopRun);
        } else if self.list.take().is_none()
            && let Some(rise) = self.rise.as_mut().filter(|rise| !rise.is_leaving())
        {
            rise.leave();
            turn.asks.push(Ask::Keys(Keys::None));
        }
    }

    fn run(&mut self, turn: &mut Turn) {
        let (Some(action), true) = (self.action, self.button().1) else {
            return;
        };
        let files = self.paths();
        (self.problem, self.list, self.aside) = (None, None, true);
        self.cards = Some(Cards::new(action, &files));
        let options = self.options.clone();
        let job = Job {
            action,
            files,
            options,
        };
        turn.asks.extend([Ask::Keys(Keys::None), Ask::Run(job)]);
    }

    pub(crate) fn tick(&mut self, now: Instant, dt: f32) -> Pulse {
        let mut pulse = Pulse::Rest;
        if let Some(cards) = &mut self.cards {
            let (gone, next) = cards.tick(now);
            pulse = Pulse::new(next == Some(now), next);
            if gone && !self.aside {
                (self.cards, pulse) = (None, Pulse::Rest);
            }
        }
        let height = self.height(self.action);
        // Room under its first height for the tallest these files can ask for, so that no choice moves its top.
        let tallest = (actions(&self.kinds()).into_iter())
            .map(|action| self.height(Some(action)))
            .fold(height, f32::max);
        let Some(rise) = self.rise.as_mut().filter(|_| !self.aside) else {
            return pulse;
        };
        if !rise.is_leaving() {
            if !rise.is_measured() {
                self.top = STAGE.1 - tallest;
            }
            self.top = self.top.min(STAGE.1 - height);
            rise.fit(height);
        }
        let moving = rise.step(dt);
        if rise.is_gone() {
            self.rise = None;
            return pulse;
        }
        pulse.and(Pulse::new(moving, None))
    }
}

/// A moment of a clip, as its times are written: `0:07.5`.
pub fn moment(seconds: f32) -> String {
    let tenths = (seconds.max(0.0) * 10.0).round() as u32;
    let whole = Duration::from_millis(u64::from(tenths) * 100).as_secs();
    format!("{}:{:02}.{}", whole / 60, whole % 60, tenths % 10)
}
