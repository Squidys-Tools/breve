//! The stash: a tray that floats, which keeps what is dropped on it until it is taken out again or cleared.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use model::ledge::{self, Item, Kind, Ledge};
use model::transform::name_problem;

use crate::float::Float;
use crate::{Ask, Picture, Pulse, Turn};

/// Closed, with its stack, and opened, with a tile for every file.
pub const CARD: (f32, f32) = (208.0, 228.0);
pub const LIST: (f32, f32) = (300.0, 300.0);
/// Room for a menu beside the list.
pub const STAGE: (f32, f32) = (400.0, 360.0);
/// Where it comes up: under the notch, open on its files.
const UNDER: f32 = 216.0;
/// How long an empty one waits once the button is let go, for a drop still on its way.
const FOLD_EMPTY: Duration = Duration::from_millis(1200);

/// What an act is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Stack,
    File(usize),
}

/// What a menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Transform,
    Rename,
    ShowInFolder,
    CopyPath,
    Zip,
    Remove,
}

#[derive(Clone, Debug)]
pub enum Event {
    /// A drag was shaken, which brings it up.
    Shaken,
    /// The button of a drag came up.
    LetGo,
    Dropped(Vec<PathBuf>),
    /// What became of a file's new name: where it is now, or why it has the old one.
    Renamed(PathBuf, Result<PathBuf, String>),
    /// These are not where they were.
    Gone(Vec<PathBuf>),
}

#[derive(Clone, Debug)]
pub enum Act {
    Toggle,
    /// Put it away with its files.
    Close,
    /// Empty it, and put it away. The files themselves stay where they are.
    Clear,
    List,
    OpenFile(usize),
    DragOut(Of),
    /// Open the menu of this with its corner here on the stage, or put it away.
    Menu(Option<(Of, f32, f32)>),
    Choose(Choice),
    Type(String),
    /// Give the file the name that was typed.
    Commit,
    /// Leave it as it was called.
    Cancel,
    /// Put with its middle here, from the middle of the screen's top edge.
    Put(f32, f32),
}

/// A file's new name on its way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    pub path: PathBuf,
    pub typed: String,
    /// What is selected as it opens: the name without its ending.
    pub stem: usize,
    pub problem: Option<String>,
}

pub struct Stash {
    pub float: Float,
    pub files: Ledge,
    /// Every file shows, and not only the stack.
    pub list: bool,
    pub menu: Option<(Of, f32, f32)>,
    pub rename: Option<Rename>,
    pictures: HashMap<PathBuf, Picture>,
    fold_at: Option<Instant>,
}

impl Default for Stash {
    fn default() -> Self {
        Self {
            float: Float::new((0.0, UNDER + CARD.1 / 2.0)),
            files: Ledge::default(),
            list: false,
            menu: None,
            rename: None,
            pictures: HashMap::new(),
            fold_at: None,
        }
    }
}

impl Stash {
    pub fn pictures(&self) -> impl Iterator<Item = (&PathBuf, &Picture)> {
        self.pictures.iter()
    }

    fn items(&self, of: Of) -> Vec<Item> {
        match of {
            Of::Stack => self.files.items().to_vec(),
            Of::File(at) => self.files.items().get(at).cloned().into_iter().collect(),
        }
    }

    fn paths(&self, of: Of) -> Vec<PathBuf> {
        self.items(of).into_iter().map(|item| item.path).collect()
    }

    /// What can be done with these, and what each is called.
    pub fn choices(&self, of: Of) -> Vec<(Choice, &'static str)> {
        let items = self.items(of);
        let (files, one) = (
            items.iter().all(|item| item.kind == Kind::File),
            items.len() == 1,
        );
        let all = [
            (files, Choice::Transform, "Transform…"),
            (one, Choice::Rename, "Rename"),
            (one, Choice::ShowInFolder, "Show in folder"),
            (one, Choice::CopyPath, "Copy as path"),
            (!one, Choice::CopyPath, "Copy as paths"),
            (true, Choice::Zip, "Compress to ZIP file"),
            (one, Choice::Remove, "Remove from stash"),
            (!one, Choice::Remove, "Clear stash"),
        ];
        (all.into_iter())
            .filter(|(fits, ..)| *fits && !items.is_empty())
            .map(|(_, choice, label)| (choice, label))
            .collect()
    }

    fn size(&self) -> (f32, f32) {
        if self.list { LIST } else { CARD }
    }

    fn show(&mut self) {
        self.fold_at = None;
        if !self.float.is_open() {
            self.list = false;
            self.float.open(CARD);
        }
    }

    fn close(&mut self) {
        (self.menu, self.rename, self.fold_at) = (None, None, None);
        self.float.close();
    }

    /// Files sent over from the ledge.
    pub(crate) fn take(&mut self, paths: Vec<PathBuf>, asks: &mut Vec<Ask>) {
        self.add(paths, asks);
        self.show();
    }

    fn add(&mut self, paths: Vec<PathBuf>, asks: &mut Vec<Ask>) {
        let added = self.files.add(paths);
        if !added.is_empty() {
            asks.push(Ask::Stat(added));
            self.changed(asks);
        }
    }

    fn changed(&mut self, asks: &mut Vec<Ask>) {
        let items = self.files.items();
        self.pictures
            .retain(|path, _| items.iter().any(|item| item.path == *path));
        self.menu = None;
        if items.is_empty() {
            self.list = false;
            self.float.grow(CARD);
        }
        asks.push(Ask::SaveStash(ledge::serialize(items)));
    }

    pub(crate) fn stat(&mut self, answers: &[(PathBuf, bool, Option<u64>)]) {
        self.files.resolve_kinds(answers.iter().cloned());
    }

    pub(crate) fn pictured(&mut self, path: &Path, picture: &Picture) {
        if self.files.items().iter().any(|item| item.path == path) {
            self.pictures.insert(path.to_owned(), picture.clone());
        }
    }

    /// These were dragged out, and are where they were dropped.
    pub(crate) fn took_out(&mut self, paths: &[PathBuf], asks: &mut Vec<Ask>) {
        let before = self.files.len();
        for path in paths {
            self.files.remove_path(path);
        }
        if self.files.len() != before {
            self.changed(asks);
            if self.files.is_empty() {
                self.close();
            }
        }
    }

    pub(crate) fn hear(&mut self, event: Event, turn: &mut Turn) {
        match event {
            Event::Shaken => self.show(),
            Event::LetGo if self.float.is_open() && self.files.is_empty() => {
                self.fold_at = Some(turn.now + FOLD_EMPTY);
            }
            Event::LetGo => {}
            Event::Dropped(paths) => self.take(paths, turn.asks),
            Event::Renamed(from, Ok(to)) => {
                self.rename = None;
                if let Some(picture) = self.pictures.remove(&from) {
                    self.pictures.insert(to.clone(), picture);
                }
                if self.files.rename(&from, to) {
                    self.changed(turn.asks);
                }
            }
            Event::Renamed(_, Err(why)) => {
                if let Some(rename) = &mut self.rename {
                    rename.problem = Some(why);
                }
            }
            Event::Gone(paths) => {
                if self
                    .files
                    .prune(|path| !paths.iter().any(|gone| gone == path))
                    > 0
                {
                    self.changed(turn.asks);
                }
            }
        }
    }

    /// Files to transform, where that is what was chosen.
    pub(crate) fn act(&mut self, act: Act, turn: &mut Turn) -> Option<Vec<PathBuf>> {
        match act {
            Act::Toggle if self.float.is_open() => self.close(),
            Act::Toggle => self.show(),
            Act::Close => self.close(),
            Act::Clear => {
                self.files.clear();
                self.changed(turn.asks);
                self.close();
            }
            Act::List if !self.files.is_empty() => {
                self.list = !self.list;
                self.menu = None;
                self.float.grow(self.size());
            }
            Act::List => {}
            Act::OpenFile(at) => {
                turn.asks
                    .extend(self.paths(Of::File(at)).into_iter().map(Ask::OpenPath));
            }
            Act::DragOut(of) => {
                let paths = self.paths(of);
                if !paths.is_empty() {
                    turn.asks.push(Ask::DragOut(paths));
                }
            }
            Act::Menu(menu) => {
                self.rename = None;
                self.menu = menu.filter(|(of, ..)| !self.choices(*of).is_empty());
            }
            Act::Choose(choice) => {
                let (of, ..) = self.menu.take()?;
                return self.choose(choice, of, turn.asks);
            }
            Act::Type(typed) => {
                if let Some(rename) = &mut self.rename {
                    rename.problem = name_problem(&typed).map(str::to_owned);
                    rename.typed = typed;
                }
            }
            Act::Commit => {
                let rename = self.rename.take()?;
                let same = rename
                    .path
                    .file_name()
                    .is_some_and(|name| *name == *rename.typed);
                if rename.problem.is_none() && !same {
                    let ask = Ask::Rename(rename.path.clone(), rename.typed.clone());
                    turn.asks.push(ask);
                }
                if !same {
                    self.rename = Some(rename);
                }
            }
            Act::Cancel => self.rename = None,
            Act::Put(x, y) => self.float.at = (x, y),
        }
        None
    }

    fn choose(&mut self, choice: Choice, of: Of, asks: &mut Vec<Ask>) -> Option<Vec<PathBuf>> {
        let paths = self.paths(of);
        match choice {
            Choice::Transform => return Some(paths),
            Choice::Rename => {
                let item = self.items(of).into_iter().next()?;
                let name = item.name();
                let dot = name
                    .rfind('.')
                    .filter(|dot| *dot > 0 && item.kind == Kind::File);
                self.rename = Some(Rename {
                    path: item.path,
                    stem: dot.unwrap_or(name.len()),
                    typed: name,
                    problem: None,
                });
            }
            Choice::ShowInFolder => asks.extend(paths.into_iter().next().map(Ask::ShowInFolder)),
            Choice::CopyPath => {
                let lines: Vec<_> = paths
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect();
                asks.push(Ask::CopyText(lines.join("\n")));
            }
            Choice::Zip => asks.push(Ask::Zip(paths)),
            Choice::Remove => {
                for path in &paths {
                    self.files.remove_path(path);
                }
                self.changed(asks);
                if self.files.is_empty() {
                    self.close();
                }
            }
        }
        None
    }

    pub(crate) fn tick(&mut self, now: Instant, dt: f32) -> Pulse {
        if self.fold_at.is_some_and(|at| at <= now) {
            self.close();
        }
        Pulse::new(self.float.step(dt), self.fold_at)
    }
}
