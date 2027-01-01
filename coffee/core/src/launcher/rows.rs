//! What the launcher lists, and where each row of it is.

use std::ops::Range;

use model::calc::{Calculator, Options, rates};
use model::launcher::Entry;
use model::launcher::list::{Row, Section};

use super::{CARD, HEADER, Item, LIST, Launcher, ROW};
use crate::panel::in_view;
use crate::{Ask, Picture, Turn};

impl Launcher {
    /// Work out what is listed. It stays on the row of the entry `held`, or starts over from the first.
    pub(super) fn list(&mut self, held: Option<String>, turn: &mut Turn) {
        let hold = held.is_some();
        let seconds = turn.clock.seconds(turn.now);
        self.rows = self.prepared.listed(
            &self.query,
            &self.favorites,
            &self.frecency,
            &self.bindings,
            seconds,
            usize::MAX,
        );
        self.rows.extend((0..self.files.len()).map(|index| Row {
            section: Section::Files,
            index,
        }));
        self.calculate(turn);
        if self.answer.is_some() {
            let section = Section::Calculator;
            self.rows.insert(
                0,
                Row {
                    section,
                    index: usize::MAX,
                },
            );
        }
        self.items.clear();
        let (mut top, mut last) = (0.0, None);
        for (at, row) in self.rows.iter().enumerate() {
            if last != Some(row.section) {
                self.items.push((Item::Header(row.section), top));
                top += HEADER;
                last = Some(row.section);
            }
            self.items.push((Item::Row(at), top));
            top += height(row.section);
        }
        let found = held.and_then(|id| {
            (0..self.rows.len()).find(|&at| self.entry(at).is_some_and(|entry| entry.id == id))
        });
        self.selected = found.unwrap_or(0);
        if !hold {
            self.reveal += 1;
        }
        if self.sheet.is_open() {
            self.show(self.in_sight(0.0), turn);
        }
    }

    pub(super) fn calculate(&mut self, turn: &mut Turn) {
        self.answer = None;
        // An alias the person gave is what they mean by it, even one that works out.
        if self.query.trim().is_empty() || self.bindings.is_alias(&self.query) {
            return;
        }
        if rates::mentions(&self.query, self.rates.as_deref()) && !self.asked_rates {
            self.asked_rates = true;
            turn.asks.push(Ask::Rates);
        }
        let rates = self.rates.clone();
        let time = turn.clock.time(turn.now);
        let calculator = (self.calculator)
            .get_or_insert_with(|| Calculator::with_rates(Options::default(), rates));
        self.answer = match time {
            Some(time) => calculator.answer_at(&self.query, &time),
            None => calculator.answer(&self.query),
        };
    }

    pub fn icons(&self) -> impl Iterator<Item = (&String, &Picture)> {
        self.icons
            .iter()
            .filter_map(|(id, icon)| Some((id, icon.as_ref()?)))
    }

    /// Which items a list scrolled to `offset` has in view, and a little beyond.
    pub fn in_sight(&self, offset: f32) -> Range<usize> {
        let first = self.items.partition_point(|(_, top)| *top <= offset);
        let end = self.items.partition_point(|(_, top)| *top < offset + LIST);
        first.saturating_sub(3)..(end + 2).min(self.items.len())
    }

    pub fn items(&self) -> &[(Item, f32)] {
        &self.items
    }

    /// How tall everything listed is together.
    pub fn tall(&self) -> f32 {
        self.place(self.rows.len().saturating_sub(1))
            .map_or(0.0, |(top, height)| top + height)
    }

    /// Where row `at` is in the list, and its height.
    pub fn place(&self, at: usize) -> Option<(f32, f32)> {
        let row = self.rows.get(at)?;
        let found = self.items.iter().find(|(item, _)| *item == Item::Row(at));
        found.map(|(_, top)| (*top, height(row.section)))
    }

    /// How far to scroll for the chosen row, and the header over the first, to be in view.
    pub fn in_view(&self, offset: f32) -> f32 {
        let Some((top, height)) = self.place(self.selected) else {
            return 0.0;
        };
        let top = if self.selected == 0 { 0.0 } else { top };
        in_view(offset, LIST, top, height)
    }

    pub fn entry(&self, at: usize) -> Option<&Entry> {
        let row = self.rows.get(at)?;
        match row.section {
            Section::Files => self.files.get(row.index),
            Section::Calculator => None,
            Section::Favorites
            | Section::Frequent
            | Section::Applications
            | Section::Commands
            | Section::Results => self.entries.get(row.index),
        }
    }

    /// The entry it is on, to stay on while what is listed changes.
    pub(super) fn held(&self) -> Option<String> {
        self.entry(self.selected).map(|entry| entry.id.clone())
    }

    pub fn is_answer(&self, at: usize) -> bool {
        self.rows
            .get(at)
            .is_some_and(|row| row.section == Section::Calculator)
    }

    pub fn alias(&self, entry: &Entry) -> Option<&str> {
        self.bindings.alias(&entry.id)
    }
}

fn height(section: Section) -> f32 {
    match section {
        Section::Calculator => CARD,
        Section::Favorites
        | Section::Frequent
        | Section::Applications
        | Section::Commands
        | Section::Results
        | Section::Files => ROW,
    }
}
