//! Clipboard history: what was copied, the palette that finds it again, and what goes back. What is
//! kept, how it is listed and what pastes together is `model::clipboard` and its neighbours.

use std::collections::HashMap;
use std::path::PathBuf;

use model::clip_actions::{self, Action};
use model::clip_batch::batches;
use model::clip_kind::Kind;
use model::clip_list::{Section, listed, section};
use model::clipboard::{Added, Content, Entry, History};

use crate::panel::{Panel, Step, in_view};
use crate::sheet::Sheet;
use crate::{Ask, Keys, Picture, Pulse, Turn};

pub const SIZE: (f32, f32) = (760.0, 500.0);
pub const SEARCH: f32 = 60.0;
pub const FOOTER: f32 = 48.0;
pub const ROW: f32 = 38.0;
pub const HEADER: f32 = 30.0;
/// How wide the list is, and how tall.
pub const LIST: (f32, f32) = (286.0, SIZE.1 - SEARCH - FOOTER);
/// How long an entry is kept that isn't pinned.
const KEEP: u64 = 7 * 86_400;
/// The most the palette lists.
const SHOWN: usize = 100;

/// What a picture here is of.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Of {
    /// The copied image of the entry with this id.
    Image(u64),
    /// A file, or the app that copied something.
    Path(PathBuf),
}

#[derive(Clone, Debug)]
pub enum Event {
    /// What was kept before.
    Kept(Vec<Entry>),
    /// Something was copied, by this app, with its picture where it is an image.
    Copied(Content, Option<PathBuf>, Option<Picture>),
    Picture(Of, Picture),
    /// The text read on the image of the entry with this id.
    Read(u64, String),
}

#[derive(Clone, Debug)]
pub enum Act {
    Toggle,
    /// Escape: out of the panel, of what is marked, of the search, and then of the palette.
    Back,
    Close,
    Type(String),
    Step(Step),
    Point(usize),
    PointAction(usize),
    /// Enter: paste what is marked, or the row it is on.
    Enter,
    /// Only what is pinned, or everything.
    Pinned(bool),
    Panel,
    Do(Action),
}

/// What the system keeps of the history between runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Store {
    Save(Entry),
    Forget(Vec<u64>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Header(Section),
    Row(usize),
}

pub struct Clipboard {
    pub sheet: Sheet,
    pub query: String,
    pub selected: usize,
    pub pinned_only: bool,
    pub panel: Option<Panel>,
    /// Counts each time the chosen row has to be brought into view.
    pub reveal: u32,
    history: History,
    /// The entries listed, by their ids, which hold while the history changes under them.
    shown: Vec<u64>,
    items: Vec<(Item, f32)>,
    /// What is pasted together, in the order it was marked.
    marked: Vec<u64>,
    pictures: HashMap<Of, Option<Picture>>,
}

impl Default for Clipboard {
    fn default() -> Self {
        Self {
            sheet: Sheet::new(SIZE.1),
            query: String::new(),
            selected: 0,
            pinned_only: false,
            panel: None,
            reveal: 0,
            history: History::default(),
            shown: Vec::new(),
            items: Vec::new(),
            marked: Vec::new(),
            pictures: HashMap::new(),
        }
    }
}

impl Clipboard {
    pub(crate) fn hear(&mut self, event: Event, turn: &mut Turn) {
        match event {
            Event::Kept(entries) => self.history = History::restore(entries),
            Event::Copied(content, app, picture) => {
                let now = turn.clock.seconds(turn.now);
                let id = match self.history.add(content, app, now) {
                    Added::New(id) | Added::Bumped(id) => id,
                    Added::Skipped => return,
                };
                if let Some(picture) = picture {
                    self.pictures.insert(Of::Image(id), Some(picture));
                }
                self.save(id, turn);
                self.prune(turn);
            }
            Event::Picture(of, picture) => {
                self.pictures.insert(of, Some(picture));
                return;
            }
            Event::Read(id, text) => {
                if !self.history.set_image_text(id, text) {
                    return;
                }
                self.save(id, turn);
            }
        }
        self.list(true, turn);
    }

    pub(crate) fn act(&mut self, act: Act, turn: &mut Turn) {
        match act {
            Act::Toggle if self.sheet.is_open() => self.close(turn),
            Act::Toggle => {
                self.query.clear();
                self.marked.clear();
                self.panel = None;
                self.pinned_only = false;
                self.sheet.open();
                turn.asks.push(Ask::Keys(Keys::Palette));
                self.list(false, turn);
            }
            Act::Back if self.panel.is_some() => self.panel = None,
            Act::Back if !self.marked.is_empty() => self.marked.clear(),
            Act::Back if !self.query.is_empty() => {
                self.query.clear();
                self.list(false, turn);
            }
            Act::Back | Act::Close => self.close(turn),
            Act::Type(typed) => match &mut self.panel {
                Some(panel) => panel.type_in(typed),
                None if typed == self.query => {}
                None => {
                    self.query = typed;
                    self.list(false, turn);
                }
            },
            Act::Step(step) => self.step(step),
            Act::Point(at) => self.selected = at,
            Act::PointAction(at) => {
                if let Some(panel) = &mut self.panel {
                    panel.lit = at;
                }
            }
            Act::Enter => {
                let chosen = self
                    .panel
                    .as_ref()
                    .map(|panel| (self.actions(&panel.search), panel.lit));
                match chosen {
                    None => self.run(Action::Paste, turn),
                    Some((actions, lit)) => {
                        if let Some(action) = actions.get(lit) {
                            self.run(*action, turn);
                        }
                    }
                }
            }
            Act::Pinned(only) => {
                self.pinned_only = only;
                self.list(false, turn);
            }
            Act::Panel => {
                self.panel = match self.panel {
                    None if self.chosen().is_some() => Some(Panel::default()),
                    None | Some(_) => None,
                }
            }
            Act::Do(action) => {
                if self.actions("").contains(&action) {
                    self.run(action, turn);
                }
            }
        }
    }

    fn close(&mut self, turn: &mut Turn) {
        if self.sheet.is_open() {
            self.sheet.close();
            turn.asks.push(Ask::Keys(Keys::None));
        }
    }

    fn step(&mut self, step: Step) {
        let actions = (self.panel.as_ref()).map(|panel| self.actions(&panel.search).len());
        match (&mut self.panel, actions) {
            (Some(panel), Some(count)) => panel.lit = step.from(panel.lit, count),
            _ => {
                self.selected = step.from(self.selected, self.shown.len());
                self.reveal += 1;
            }
        }
    }

    fn run(&mut self, action: Action, turn: &mut Turn) {
        self.panel = None;
        let Some(id) = self.chosen().map(|entry| entry.id) else {
            return;
        };
        match action {
            Action::Paste | Action::Copy => {
                let ids = if self.marked.is_empty() {
                    vec![id]
                } else {
                    self.marked.clone()
                };
                let taken = ids.iter().filter_map(|id| self.history.get(*id));
                let all = batches(taken, "\n");
                turn.asks.push(match action {
                    Action::Paste => Ask::Paste(all),
                    _ => Ask::Copy(all),
                });
                self.close(turn);
            }
            Action::Mark => self.marked.push(id),
            Action::Unmark => self.marked.retain(|marked| *marked != id),
            Action::Pin | Action::Unpin => {
                self.history.set_pinned(id, action == Action::Pin);
                self.save(id, turn);
                self.list(true, turn);
            }
            Action::Delete => {
                self.history.remove(id);
                self.forget(&[id], turn);
                self.list(true, turn);
            }
        }
    }

    /// Everything but what is pinned is forgotten.
    pub(crate) fn clear(&mut self, turn: &mut Turn) {
        let gone = self.history.clear();
        self.forget(&gone, turn);
        self.list(false, turn);
    }

    fn save(&self, id: u64, turn: &mut Turn) {
        let entry = self.history.get(id).cloned();
        turn.asks.extend(entry.map(Store::Save).map(Ask::Store));
    }

    fn forget(&mut self, ids: &[u64], turn: &mut Turn) {
        if ids.is_empty() {
            return;
        }
        for id in ids {
            self.pictures.remove(&Of::Image(*id));
        }
        self.marked.retain(|id| !ids.contains(id));
        turn.asks.push(Ask::Store(Store::Forget(ids.to_vec())));
    }

    /// Let go of what has been kept long enough.
    fn prune(&mut self, turn: &mut Turn) {
        let gone = self.history.prune(turn.clock.seconds(turn.now), Some(KEEP));
        self.forget(&gone, turn);
    }

    /// Work out what is listed. `hold`: stay on the entry it is on, wherever that is now.
    fn list(&mut self, hold: bool, turn: &mut Turn) {
        if !self.sheet.is_open() {
            return;
        }
        let held = self.chosen().filter(|_| hold).map(|entry| entry.id);
        let entries = self.history.entries();
        let kinds: Vec<Kind> = entries.iter().map(|entry| entry.content.kind()).collect();
        let shown = listed(entries, &kinds, &self.query, self.pinned_only, SHOWN);
        self.shown = shown.iter().map(|at| entries[*at].id).collect();
        let midnight = turn.clock.midnight(turn.now);
        self.items.clear();
        let (mut top, mut last) = (0.0, None);
        for (at, entry) in shown.iter().enumerate() {
            let under = section(&entries[*entry], midnight);
            if last != Some(under) {
                self.items.push((Item::Header(under), top));
                top += HEADER;
                last = Some(under);
            }
            self.items.push((Item::Row(at), top));
            top += ROW;
        }
        let found = held.and_then(|id| self.shown.iter().position(|shown| *shown == id));
        self.selected = match (found, hold) {
            (Some(at), _) => at,
            (None, true) => self.selected.min(self.shown.len().saturating_sub(1)),
            (None, false) => 0,
        };
        if !hold {
            self.reveal += 1;
        }
        self.want(turn);
    }

    /// Ask for the pictures of what is listed that haven't been asked for.
    fn want(&mut self, turn: &mut Turn) {
        let shown = self.shown.iter().filter_map(|id| self.history.get(*id));
        let wanted = shown.flat_map(|entry| {
            let own = match &entry.content {
                Content::Text(_) => None,
                Content::Image { .. } => Some(Of::Image(entry.id)),
                Content::Files(files) => files.first().cloned().map(Of::Path),
            };
            own.into_iter().chain(entry.app.clone().map(Of::Path))
        });
        let mut new: Vec<Of> = wanted
            .filter(|of| !self.pictures.contains_key(of))
            .collect();
        new.dedup();
        if !new.is_empty() {
            self.pictures
                .extend(new.iter().map(|of| (of.clone(), None)));
            turn.asks.push(Ask::ClipPictures(new));
        }
    }

    /// The entry it is on.
    pub fn chosen(&self) -> Option<&Entry> {
        self.entry(self.selected)
    }

    pub fn entry(&self, at: usize) -> Option<&Entry> {
        self.history.get(*self.shown.get(at)?)
    }

    pub fn is_empty(&self) -> bool {
        self.history.entries().is_empty()
    }

    /// How many are listed, and how many are marked.
    pub fn counts(&self) -> (usize, usize) {
        (self.shown.len(), self.marked.len())
    }

    /// The place of an entry among those pasted together, from 1.
    pub fn mark(&self, id: u64) -> Option<usize> {
        self.marked
            .iter()
            .position(|marked| *marked == id)
            .map(|at| at + 1)
    }

    /// What can be done with the entry it is on, of what `search` leaves.
    pub fn actions(&self, search: &str) -> Vec<Action> {
        self.chosen().map_or_else(Vec::new, |entry| {
            clip_actions::actions(entry.pinned, self.mark(entry.id).is_some(), search)
        })
    }

    pub fn pictures(&self) -> impl Iterator<Item = (&Of, &Picture)> {
        self.pictures
            .iter()
            .filter_map(|(of, picture)| Some((of, picture.as_ref()?)))
    }

    pub fn items(&self) -> &[(Item, f32)] {
        &self.items
    }

    pub fn tall(&self) -> f32 {
        self.items.last().map_or(0.0, |(_, top)| top + ROW)
    }

    /// Where row `at` is in the list.
    pub fn place(&self, at: usize) -> Option<f32> {
        let found = self.items.iter().find(|(item, _)| *item == Item::Row(at));
        found.map(|(_, top)| *top)
    }

    /// How far to scroll for the chosen row, and the header over the first, to be in view.
    pub fn in_view(&self, offset: f32) -> f32 {
        let Some(top) = self.place(self.selected) else {
            return 0.0;
        };
        match self.selected {
            0 => 0.0,
            _ => in_view(offset, LIST.1, top, ROW),
        }
    }

    /// `turn` is for what has expired, which goes the moment it does.
    pub(crate) fn tick(&mut self, dt: f32, turn: &mut Turn) -> Pulse {
        let seconds = turn.clock.seconds(turn.now);
        let expiry = self.history.next_expiry(Some(KEEP));
        if expiry.is_some_and(|at| at <= seconds) {
            self.prune(turn);
            self.list(true, turn);
        }
        let next = self.history.next_expiry(Some(KEEP));
        let moving = self.sheet.tick(dt);
        Pulse::new(moving, next.and_then(|at| turn.clock.when(at, turn.now)))
    }
}
