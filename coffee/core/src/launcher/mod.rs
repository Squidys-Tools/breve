//! The launcher: a search over apps, commands and files, the calculator in it, and what can be done
//! with the row it is on. What ranks, works out and applies is `model::launcher` and `model::calc`.

use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use model::calc::rates::Rates;
use model::calc::{Answer, Calculator};
use model::launcher::actions::Action;
use model::launcher::bindings::Bindings;
use model::launcher::favorites::Favorites;
use model::launcher::frecency::Frecency;
use model::launcher::list::{Prepared, Row, Section};
use model::launcher::{Entry, Kind};

use crate::panel::{Panel, Step};
use crate::sheet::Sheet;
use crate::{Ask, Keys, Picture, Pulse, Turn};

mod rows;
mod run;

pub const SIZE: (f32, f32) = (720.0, 484.0);
pub const SEARCH: f32 = 56.0;
pub const FOOTER: f32 = 48.0;
pub const ROW: f32 = 44.0;
pub const HEADER: f32 = 28.0;
/// The calculator's answer.
pub const CARD: f32 = 96.0;
/// How tall the list is: a header and eight rows.
pub const LIST: f32 = SIZE.1 - SEARCH - FOOTER;
/// How many files are listed under the apps.
const FILES: usize = 20;

/// What the system tells the launcher.
#[derive(Clone, Debug)]
pub enum Event {
    /// Every app and command there is.
    Entries(Vec<Entry>),
    /// The files whose names fit this search.
    Files(String, Vec<Entry>),
    Rates(Arc<Rates>),
    Kept(Keep, String),
    /// An app's icon, by the app's id.
    Icon(String, Picture),
}

/// What the launcher has kept from one run to the next, each as its rules in `model` write it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Favorites,
    Frecency,
    Bindings,
}

#[derive(Clone, Debug)]
pub enum Act {
    Toggle,
    /// Escape: out of the panel, then out of the launcher.
    Back,
    Close,
    Type(String),
    Step(Step),
    /// The pointer moved onto a row of the list, or of the panel.
    Point(usize),
    PointAction(usize),
    /// These items are in view, and need their icons.
    Show(Range<usize>),
    /// Enter, or a click on the row it is on.
    Enter,
    /// The actions of the row it is on, shown or put away.
    Panel,
    /// Do this with the row it is on, if it can be done.
    Do(Action),
}

/// What is listed, in order, each at its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Header(Section),
    Row(usize),
}

pub struct Launcher {
    pub sheet: Sheet,
    pub query: String,
    pub selected: usize,
    pub panel: Option<Panel>,
    /// The panel asks for the row's alias instead of listing actions.
    pub naming: bool,
    pub answer: Option<Answer>,
    /// Counts each time the chosen row has to be brought into view.
    pub reveal: u32,
    entries: Vec<Entry>,
    prepared: Prepared,
    files: Vec<Entry>,
    rows: Vec<Row>,
    items: Vec<(Item, f32)>,
    favorites: Favorites,
    frecency: Frecency,
    bindings: Bindings,
    calculator: Option<Calculator>,
    /// The icons asked for so far, and those that came.
    icons: HashMap<String, Option<Picture>>,
    rates: Option<Arc<Rates>>,
    asked_rates: bool,
}

impl Default for Launcher {
    fn default() -> Self {
        Self {
            sheet: Sheet::new(SIZE.1),
            query: String::new(),
            selected: 0,
            panel: None,
            naming: false,
            answer: None,
            reveal: 0,
            entries: Vec::new(),
            prepared: Prepared::new(&[]),
            files: Vec::new(),
            rows: Vec::new(),
            items: Vec::new(),
            favorites: Favorites::default(),
            frecency: Frecency::default(),
            bindings: Bindings::default(),
            calculator: None,
            icons: HashMap::new(),
            rates: None,
            asked_rates: false,
        }
    }
}

impl Launcher {
    pub(crate) fn hear(&mut self, event: Event, turn: &mut Turn) {
        let held = self.held();
        match event {
            Event::Entries(entries) => {
                self.prepared = Prepared::new(&entries);
                self.entries = entries;
            }
            Event::Icon(id, icon) => {
                self.icons.insert(id, Some(icon));
                return;
            }
            // An answer to an older search says nothing about this one.
            Event::Files(query, _) if query != self.query => return,
            Event::Files(_, mut files) => {
                files.truncate(FILES);
                self.files = files;
            }
            Event::Rates(rates) => {
                self.rates = Some(rates);
                self.calculator = None;
            }
            Event::Kept(Keep::Favorites, text) => self.favorites = Favorites::from_json(&text),
            Event::Kept(Keep::Frecency, text) => self.frecency = Frecency::from_json(&text),
            Event::Kept(Keep::Bindings, text) => self.bindings = Bindings::from_json(&text),
        }
        self.list(held, turn);
    }

    /// The command to run that the launcher leaves to breve, if the act comes to one.
    pub(crate) fn act(&mut self, act: Act, turn: &mut Turn) -> Option<String> {
        match act {
            Act::Toggle if self.sheet.is_open() => self.close(turn),
            Act::Toggle => {
                self.query.clear();
                self.files.clear();
                self.panel = None;
                turn.asks.extend([Ask::Entries, Ask::Keys(Keys::Palette)]);
                self.sheet.open();
                self.list(None, turn);
            }
            Act::Back if self.panel.is_some() => self.panel = None,
            Act::Back | Act::Close => self.close(turn),
            Act::Type(typed) => self.type_in(typed, turn),
            Act::Step(step) => self.step(step),
            Act::Show(items) => self.show(items, turn),
            Act::Point(at) => self.selected = at,
            Act::PointAction(at) => {
                if let Some(panel) = &mut self.panel {
                    panel.lit = at;
                }
            }
            Act::Panel => {
                self.naming = false;
                self.panel = match self.panel {
                    None if self.selected < self.rows.len() => Some(Panel::default()),
                    None | Some(_) => None,
                }
            }
            Act::Enter => return self.enter(turn),
            Act::Do(action) => {
                if self.actions("").contains(&action) {
                    return self.run(action, turn);
                }
            }
        }
        None
    }

    fn close(&mut self, turn: &mut Turn) {
        if self.sheet.is_open() {
            self.sheet.close();
            turn.asks.push(Ask::Keys(Keys::None));
        }
    }

    fn type_in(&mut self, typed: String, turn: &mut Turn) {
        if let Some(panel) = &mut self.panel {
            panel.type_in(typed);
        } else if typed != self.query {
            self.query = typed;
            if self.query.trim().chars().count() >= 2 {
                turn.asks.push(Ask::FindFiles(self.query.clone()));
            } else {
                self.files.clear();
            }
            self.list(None, turn);
        }
    }

    fn show(&mut self, items: Range<usize>, turn: &mut Turn) {
        let shown = self.items.get(items).unwrap_or_default();
        let apps = shown.iter().filter_map(|(item, _)| match item {
            Item::Header(_) => None,
            Item::Row(at) => self.entry(*at).filter(|entry| entry.kind == Kind::App),
        });
        let new: Vec<String> = (apps.map(|entry| entry.id.clone()))
            .filter(|id| !self.icons.contains_key(id))
            .collect();
        if !new.is_empty() {
            self.icons.extend(new.iter().map(|id| (id.clone(), None)));
            turn.asks.push(Ask::Icons(new));
        }
    }

    fn step(&mut self, step: Step) {
        let actions = (self.panel.as_ref()).map(|panel| self.actions(&panel.search).len());
        match (&mut self.panel, actions) {
            (Some(panel), Some(count)) => panel.lit = step.from(panel.lit, count),
            _ => {
                self.selected = step.from(self.selected, self.rows.len());
                self.reveal += 1;
            }
        }
    }

    pub(crate) fn tick(&mut self, dt: f32) -> Pulse {
        Pulse::new(self.sheet.tick(dt), None)
    }
}

/// A file as the launcher lists it.
pub fn file(path: &Path) -> Entry {
    Entry {
        id: model::launcher::files::id_of(path),
        name: path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned(),
        kind: Kind::File,
        path: Some(path.to_owned()),
        quick: Vec::new(),
    }
}
