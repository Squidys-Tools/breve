//! The launcher's list: reading the index and the commands into entries, filtering them into rows
//! under section headers as the query changes, and keeping the selected row in view. Its rows and
//! headers have fixed heights, so where each one sits is known without laying it out.

use std::ops::Range;
use std::sync::Arc;

use gpui::{Context, point, px};

use super::palette::{Item, Page, Palette, now};
use super::view::{ICON, LIST, ROW};
use super::{commands, index, shortcuts, store};
use crate::log::LogErr;
use model::launcher::list::{Prepared, Section};
use model::launcher::{Entry, Kind};

impl Palette {
    /// Read the cached index now, list it, and refresh it once on a worker thread.
    pub(super) fn load(&mut self, cx: &mut Context<Self>) {
        self.loaded = true;
        index::load();
        self.reload_index(cx);
        self.follow_files(cx);
        let refresh = index::refresh();
        cx.spawn(async move |this, cx| {
            if refresh.recv().await.is_ok() {
                this.update(cx, |this, cx| {
                    this.reload_index(cx);
                    shortcuts::arm(cx);
                })
                .log_err();
            }
        })
        .detach();
    }

    /// The index or the commands changed; keep the selected entry where it still exists.
    fn reload_index(&mut self, cx: &mut Context<Self>) {
        let held = (self.listed(self.selected)).map(|entry| entry.id.clone());
        let apps = index::current();
        let commands = commands::entries(cx);
        let mut entries = Vec::with_capacity(apps.len() + commands.len());
        entries.extend(apps.iter().cloned());
        entries.extend(commands);
        self.entries = Arc::from(entries);
        self.prepared = Prepared::new(&self.entries);
        self.refilter_holding(cx, held, true);
    }

    /// Filter the prepared entries into rows, then flatten the rows and their section headers.
    pub(super) fn refilter(&mut self, cx: &mut Context<Self>, preserve: bool) {
        let held = preserve
            .then(|| self.listed(self.selected).map(|entry| entry.id.clone()))
            .flatten();
        self.refilter_holding(cx, held, preserve);
    }

    fn refilter_holding(&mut self, cx: &mut Context<Self>, held: Option<String>, preserve: bool) {
        self.read_bindings();
        self.rows = self.prepared.listed(
            &self.query,
            &store::favorites(),
            &store::frecency(),
            &self.bindings,
            now(),
            usize::MAX,
        );
        self.list_files();
        self.calculate(cx);
        // Its entry removed from the index, the actions panel has nothing to act on.
        if let Some(panel) = &self.panel
            && self.position(&panel.id).is_none()
        {
            self.panel = None;
        }
        if let Some(assign) = &self.assign
            && self.position(&assign.entry.id).is_none()
        {
            self.assign = None;
        }
        self.rebuild_items();
        if !preserve {
            self.scroll.set_offset(point(px(0.0), px(0.0)));
        }
        let at = held
            .and_then(|id| self.listed_position(&id))
            .unwrap_or(0)
            .min(self.rows.len().saturating_sub(1));
        self.select_listed(at, cx);
        // The rows moved under it: the highlight moves with them rather than chasing them.
        self.snap_cursor();
        let end = self.items.len().min(24);
        self.fetch_icons(0..end, cx);
    }

    fn read_bindings(&mut self) {
        self.bindings = store::bindings();
        self.shortcuts = (self.bindings.shortcuts().into_iter())
            .map(|bound| (bound.id, bound.hotkey))
            .collect();
        if cfg!(windows) {
            for entry in &*self.entries {
                if let Some(shortcut) = shortcuts::own(&entry.id) {
                    self.shortcuts.insert(entry.id.clone(), shortcut.get());
                }
            }
        }
    }

    fn rebuild_items(&mut self) {
        self.items.clear();
        self.tops.clear();
        self.tops.push(0.0);
        let mut last = None;
        for at in 0..self.rows.len() {
            let section = self.rows[at].section;
            if last != Some(section) {
                self.push_item(Item::Header(section));
                last = Some(section);
            }
            self.push_item(Item::Row(at));
        }
    }

    pub(super) fn item_height(&self, item: Item) -> f32 {
        match item {
            Item::Header(_) => super::view::HEADER,
            Item::Row(at) => self.row_height(at),
        }
    }

    fn push_item(&mut self, item: Item) {
        let top = self.tops.last().copied().unwrap_or(0.0) + self.item_height(item);
        self.items.push(item);
        self.tops.push(top);
    }

    /// The rows' height, without the room kept below them for the footer.
    pub(super) fn rows_height(&self) -> f32 {
        self.tops.last().copied().unwrap_or(0.0)
    }

    /// Which flattened items are in or near the scrolled viewport.
    pub(super) fn visible_items(&self, overdraw: usize) -> Range<usize> {
        let len = self.items.len();
        if len == 0 {
            return 0..0;
        }
        let scroll_top = (-f32::from(self.scroll.offset().y)).max(0.0);
        let scroll_bottom = scroll_top + LIST;
        let first = self.tops[1..=len].partition_point(|bottom| *bottom <= scroll_top);
        let end = self.tops[..len].partition_point(|top| *top < scroll_bottom);
        first.saturating_sub(overdraw)..end.saturating_add(overdraw).min(len)
    }

    /// Select row `at` of what is shown, the list or the page of files (the last, past the end).
    pub(super) fn select(&mut self, at: usize, cx: &mut Context<Self>) {
        match &mut self.page {
            Page::Files(finder) => {
                finder.select(at);
                cx.notify();
            }
            Page::List | Page::Emoji(_) | Page::History(_) | Page::Snippets(_) => {
                self.select_listed(at, cx);
            }
        }
    }

    /// Select the list's row `at`, bring it into view and move the highlight.
    fn select_listed(&mut self, at: usize, cx: &mut Context<Self>) {
        self.selected = at.min(self.rows.len().saturating_sub(1));
        if self.rows.is_empty() {
            self.cursor.set_target(0.0);
            cx.notify();
            return;
        }
        if let Some(item) = self.item_of_row(self.selected) {
            self.ensure_visible(item);
        }
        self.cursor.set_target(self.row_top(self.selected));
        // Home, End or a page away, the list jumps; a highlight flying in from off screen won't.
        if (self.cursor.target - self.cursor.value).abs() > 6.0 * ROW {
            self.snap_cursor();
        }
        cx.notify();
    }

    /// Moving the pointer over a row selects it; keyboard movement under a still pointer doesn't.
    pub(super) fn hover_row(&mut self, at: usize, cx: &mut Context<Self>) {
        if at != self.selected && self.panel.is_none() && self.assign.is_none() {
            self.select(at, cx);
        }
    }

    /// What row `at` of what is shown opens.
    pub(super) fn entry(&self, at: usize) -> Option<&Entry> {
        match self.finder() {
            Some(finder) => finder.entry(at),
            None => self.listed(at),
        }
    }

    fn listed(&self, at: usize) -> Option<&Entry> {
        let row = self.rows.get(at)?;
        match row.section {
            Section::Files => self.files.get(row.index).map(|file| &file.entry),
            Section::Calculator
            | Section::Favorites
            | Section::Frequent
            | Section::Applications
            | Section::Commands
            | Section::Results => self.entries.get(row.index),
        }
    }

    pub(super) fn position(&self, id: &str) -> Option<usize> {
        match self.finder() {
            Some(finder) => finder.position(id),
            None => self.listed_position(id),
        }
    }

    fn listed_position(&self, id: &str) -> Option<usize> {
        if id == model::calc::ID {
            return (0..self.rows.len()).find(|&at| self.is_answer(at));
        }
        (0..self.rows.len()).find(|&at| self.listed(at).is_some_and(|entry| entry.id == id))
    }

    fn item_of_row(&self, at: usize) -> Option<usize> {
        self.items.iter().position(|item| {
            if let Item::Row(row) = *item {
                row == at
            } else {
                false
            }
        })
    }

    /// Where row `at` starts in the whole list, below its rows and section headers.
    fn row_top(&self, at: usize) -> f32 {
        let Some(item) = self.item_of_row(at) else {
            return 0.0;
        };
        self.tops.get(item).copied().unwrap_or(0.0)
    }

    /// Keep the selected row inside the part of the list not covered by the footer.
    fn ensure_visible(&self, item: usize) {
        let Some(&top) = self.tops.get(item) else {
            return;
        };
        let bottom = self.tops.get(item + 1).copied().unwrap_or(top);
        let offset = (-f32::from(self.scroll.offset().y)).max(0.0);
        let target = if top < offset {
            top
        } else if bottom > offset + LIST {
            bottom - LIST
        } else {
            return;
        };
        self.scroll.set_offset(point(px(0.0), px(-target.max(0.0))));
    }

    fn snap_cursor(&mut self) {
        self.cursor.value = self.cursor.target;
        self.cursor.velocity = 0.0;
    }

    /// Ask for the shell icons of the first apps in `items`; already asked ones cost nothing.
    pub(super) fn fetch_icons(&mut self, items: Range<usize>, cx: &mut Context<Self>) {
        self.fetch_file_icons(items.clone(), cx);
        let size = (ICON * self.scale).round().max(1.0) as u32;
        let mut ids = Vec::new();
        for item in self.items.get(items).unwrap_or(&[]) {
            if let Item::Row(at) = *item
                && let Some(entry) = self.entry(at)
                && entry.kind == Kind::App
            {
                ids.push(entry.id.clone());
            }
            if ids.len() == 24 {
                break;
            }
        }
        self.icons
            .fetch(ids, size, cx, |palette: &mut Self| &mut palette.icons);
    }
}
