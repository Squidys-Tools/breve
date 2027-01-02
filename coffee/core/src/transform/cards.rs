//! The column of cards a run shows while the panel stands aside: one for each file, or one for them all.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use model::transform::Action;
use model::transform_card::Made;

/// How long the cards stay once the last is done, and how long they take to fade.
const LINGER: Duration = Duration::from_secs(6);
const FADE: Duration = Duration::from_millis(200);

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Waiting,
    /// How far it is, 0 to 1, and what it says instead of the action's own word.
    Working(f32, Option<String>),
    Done(Made, PathBuf),
}

#[derive(Clone, Debug)]
pub struct Card {
    pub source: PathBuf,
    pub status: Status,
    /// What it made is on the clipboard.
    pub copied: bool,
    pub gone: bool,
}

pub struct Cards {
    pub action: Action,
    cards: Vec<Card>,
    hovered: bool,
    /// The run is over.
    finished: bool,
    /// When they begin to go, once that is settled.
    until: Option<Instant>,
    /// How much of them shows.
    pub shown: f32,
}

impl Cards {
    pub(crate) fn new(action: Action, files: &[PathBuf]) -> Self {
        let many = !action.combines() && action != Action::Rename;
        let sources = files.iter().take(if many { usize::MAX } else { 1 });
        let cards = sources.map(|source| Card {
            source: source.clone(),
            status: Status::Waiting,
            copied: false,
            gone: false,
        });
        Self {
            action,
            cards: cards.collect(),
            hovered: false,
            finished: false,
            until: None,
            shown: 1.0,
        }
    }

    /// Those that show, each by its place in the run.
    pub fn showing(&self) -> impl Iterator<Item = (usize, &Card)> {
        self.cards.iter().enumerate().filter(|(_, card)| !card.gone)
    }

    pub(crate) fn status(&mut self, at: usize, status: Status) {
        if let Some(card) = self.cards.get_mut(at) {
            card.status = status;
        }
    }

    /// The run is over: a card with nothing to show goes at once, and the rest in a while.
    pub(crate) fn finish(&mut self, now: Instant) {
        self.finished = true;
        for card in &mut self.cards {
            card.gone |= !matches!(card.status, Status::Done(..));
        }
        self.until = Some(now + LINGER);
    }

    pub(crate) fn dismiss(&mut self, at: usize) {
        if let Some(card) = self.cards.get_mut(at) {
            card.gone = true;
        }
    }

    /// What card `at` made, which is then marked as copied.
    pub(crate) fn copy(&mut self, at: usize) -> Option<PathBuf> {
        let card = self.cards.get_mut(at)?;
        let Status::Done(_, made) = &card.status else {
            return None;
        };
        card.copied = true;
        Some(made.clone())
    }

    /// The file card `at` opens: what it made, or what it is made from.
    pub(crate) fn file(&self, at: usize) -> Option<PathBuf> {
        let card = self.cards.get(at)?;
        Some(match &card.status {
            Status::Done(_, made) => made.clone(),
            Status::Waiting | Status::Working(..) => card.source.clone(),
        })
    }

    /// They stay for as long as the pointer is on them.
    pub(crate) fn hover(&mut self, over: bool, now: Instant) {
        self.hovered = over;
        if self.finished {
            self.until = (!over).then_some(now + LINGER);
            self.shown = 1.0;
        }
    }

    /// Whether they have gone, and when they next change by themselves.
    pub(crate) fn tick(&mut self, now: Instant) -> (bool, Option<Instant>) {
        if self.showing().next().is_none() {
            return (true, None);
        }
        let Some(until) = self.until.filter(|_| !self.hovered) else {
            return (false, None);
        };
        let gone = now.saturating_duration_since(until).as_secs_f32() / FADE.as_secs_f32();
        self.shown = (1.0 - gone).clamp(0.0, 1.0);
        // While they fade, every frame.
        (gone >= 1.0, Some(if gone > 0.0 { now } else { until }))
    }
}
