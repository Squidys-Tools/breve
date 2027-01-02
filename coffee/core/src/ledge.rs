//! The ledge: the files parked on the notch, the page of them that shows, and how each comes and goes.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use model::ledge::{self, Kind, Ledge};
use model::pager::Step;
use model::pages::{Pages, Scrolled};
use model::spring::{Spring, SpringConfig};

use crate::{Ask, Picture, Pulse};

/// A page of files turns without a bounce.
const TURN: SpringConfig = SpringConfig {
    stiffness: 300.0,
    damping: 34.6,
    mass: 1.0,
};

#[derive(Clone, Debug)]
pub enum Act {
    /// A click on a file, with Ctrl or Shift held.
    Click {
        at: usize,
        ctrl: bool,
        shift: bool,
    },
    Remove(usize),
    /// Pressed and moved: the file goes along with the pointer, into any app.
    DragOut(usize),
    /// The system took the files it was asked to drag out.
    TookOut(Vec<PathBuf>),
    Pick,
    LetGo,
    Zip,
    ShowInFolder,
    Transform,
    Stash,
    Clear,
    Page(usize),
    Scroll {
        dx: f32,
        dy: f32,
        notch: bool,
    },
}

#[derive(Default)]
pub struct Shelf {
    pub ledge: Ledge,
    pictures: HashMap<PathBuf, Picture>,
    pages: Pages,
    slide: Option<Spring>,
}

impl Shelf {
    /// How far the row of files has moved along, in pages.
    pub fn along(&self) -> f32 {
        self.slide.map_or(0.0, |slide| slide.value / 100.0)
    }

    pub fn page(&self) -> usize {
        self.pages.at()
    }

    pub fn pages(&self) -> usize {
        ledge::pages(self.ledge.len())
    }

    pub fn pictures(&self) -> impl Iterator<Item = (&PathBuf, &Picture)> {
        self.pictures.iter()
    }

    pub(crate) fn park(&mut self, paths: Vec<PathBuf>, on_screen: bool, asks: &mut Vec<Ask>) {
        let added = self.ledge.add(paths);
        if added.is_empty() {
            return;
        }
        asks.push(Ask::Stat(added));
        // Off screen the row waits on the page the file landed on; on screen it stays where you are.
        if !on_screen {
            self.show(ledge::page_of(self.ledge.len().saturating_sub(1)), false);
        }
        self.changed(asks);
    }

    pub(crate) fn stat(&mut self, answers: Vec<(PathBuf, bool, Option<u64>)>) {
        self.ledge.resolve_kinds(answers);
    }

    pub(crate) fn picture(&mut self, path: PathBuf, picture: Picture) {
        self.pictures.insert(path, picture);
    }

    /// A swipe that had no page of files left its way is the notch's to turn.
    pub(crate) fn act(&mut self, act: Act, now: Instant, asks: &mut Vec<Ask>) -> Option<Step> {
        match act {
            Act::Click { at, ctrl, shift } => {
                if self.ledge.click(at, ctrl, shift)
                    && let Some(item) = self.ledge.items().get(at)
                {
                    asks.push(Ask::OpenPath(item.path.clone()));
                }
            }
            Act::Remove(at) => {
                if self.ledge.remove(at).is_some() {
                    self.changed(asks);
                }
            }
            Act::DragOut(at) => {
                let paths = paths(&self.ledge.targets(at));
                if !paths.is_empty() {
                    asks.push(Ask::DragOut(paths));
                }
            }
            Act::TookOut(paths) => self.take(&paths, asks),
            Act::Pick => self.ledge.toggle_picking(),
            Act::LetGo => self.ledge.deselect(),
            Act::Zip => asks.push(Ask::Zip(self.targets())),
            Act::ShowInFolder => {
                asks.extend(self.targets().into_iter().next().map(Ask::ShowInFolder));
            }
            // breve's own, before they come here.
            Act::Transform | Act::Stash => {}
            Act::Clear => {
                let paths = self.targets();
                self.take(&paths, asks);
            }
            Act::Page(at) => self.show(at, true),
            Act::Scroll { dx, dy, notch } => {
                let count = self.pages();
                match self.pages.scroll(dx, dy, notch, count, now) {
                    Scrolled::Turned => self.show(self.pages.at(), true),
                    Scrolled::Kept => {}
                    Scrolled::Passed if dx.abs() > dy.abs() => {
                        return Some(if dx < 0.0 { Step::On } else { Step::Back });
                    }
                    Scrolled::Passed => {}
                }
            }
        }
        None
    }

    /// What can be transformed of what is picked, or of everything.
    pub(crate) fn files(&self) -> Vec<PathBuf> {
        (self.ledge.picked_or_all().into_iter())
            .filter(|item| item.kind == Kind::File)
            .map(|item| item.path)
            .collect()
    }

    fn targets(&self) -> Vec<PathBuf> {
        paths(&self.ledge.picked_or_all())
    }

    /// Let what is picked go, or everything.
    pub(crate) fn give(&mut self, asks: &mut Vec<Ask>) -> Vec<PathBuf> {
        let paths = self.targets();
        self.take(&paths, asks);
        paths
    }

    fn take(&mut self, paths: &[PathBuf], asks: &mut Vec<Ask>) {
        for path in paths {
            self.ledge.remove_path(path);
        }
        self.ledge.deselect();
        self.changed(asks);
    }

    fn changed(&mut self, asks: &mut Vec<Ask>) {
        let items = self.ledge.items();
        self.pictures
            .retain(|path, _| items.iter().any(|item| item.path == *path));
        self.show(self.pages.at(), true);
        asks.push(Ask::SaveLedge(ledge::serialize(self.ledge.items())));
    }

    fn show(&mut self, at: usize, glide: bool) {
        self.pages.show(at, self.pages());
        let target = self.pages.at() as f32 * 100.0;
        let slide = self.slide.get_or_insert(Spring::new(target, TURN));
        slide.set_target(target);
        if !glide {
            *slide = Spring::new(target, TURN);
        }
    }

    pub(crate) fn tick(&mut self, dt: f32, _open: bool) -> Pulse {
        let moving = self.slide.as_mut().is_some_and(|slide| slide.step(dt));
        Pulse::new(moving, None)
    }
}

fn paths(items: &[ledge::Item]) -> Vec<PathBuf> {
    items.iter().map(|item| item.path.clone()).collect()
}
