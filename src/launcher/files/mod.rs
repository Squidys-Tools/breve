//! The files the launcher finds (`crate::file_search`): a few under the apps as something is
//! typed, and a page of their own, with the selected one shown beside the list. Tab turns to the
//! page with what was typed; Enter opens the file, Ctrl+O the folder it is in, and Ctrl+K lists
//! the rest.

mod look;
mod view;

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui::{Context, KeyDownEvent, ScrollStrategy, UniformListScrollHandle, Window};

use super::palette::{Item, Page, Palette, now};
use super::store;
use super::view::ICON;
use crate::file_search::{self, Found, Pace};
use crate::log::{LogErr, log};
use crate::os::{self, paste};
use model::launcher::files::{self as rules, FEW, SHORTEST, id_of};
use model::launcher::list::{Row, Section};
use model::launcher::{Entry, Kind};

pub(super) use look::Looks;

/// The launcher's row that opens the page.
pub(super) const ID: &str = "breve:files";
/// The most the page lists: nobody goes further down than this.
const LISTED: usize = 200;

/// A file in the list, or on the page.
pub(super) struct FileRow {
    pub entry: Entry,
    pub is_folder: bool,
    /// The folder it is in, as written under or beside its name.
    pub place: String,
}

impl FileRow {
    fn look(&self) -> Option<(PathBuf, bool)> {
        Some((self.entry.path.clone()?, self.is_folder))
    }

    fn new(found: Found) -> FileRow {
        let home = file_search::home();
        let place = found
            .path
            .parent()
            .map_or_else(String::new, |folder| rules::short(folder, home.as_deref()));
        FileRow {
            entry: Entry {
                id: id_of(&found.path),
                name: found.name,
                kind: Kind::File,
                path: Some(found.path),
                quick: Vec::new(),
            },
            is_folder: found.is_folder,
            place,
        }
    }
}

/// The page's search and selection.
pub(super) struct Finder {
    query: String,
    rows: Vec<FileRow>,
    selected: usize,
    scroll: UniformListScrollHandle,
}

impl Finder {
    pub(super) fn entry(&self, at: usize) -> Option<&Entry> {
        self.rows.get(at).map(|row| &row.entry)
    }

    pub(super) fn position(&self, id: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.entry.id == id)
    }

    pub(super) fn select(&mut self, at: usize) {
        self.selected = at.min(self.rows.len().saturating_sub(1));
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
    }

    fn chosen(&self) -> Option<&FileRow> {
        self.rows.get(self.selected)
    }
}

/// What was opened from here before, the most often first: what an empty search shows.
fn opened_before() -> Vec<Found> {
    let opened = store::opened_files().top(now(), FEW * 4);
    (opened.iter())
        .filter_map(|id| id.strip_prefix(rules::ID))
        .filter_map(|path| {
            let path = PathBuf::from(path);
            let is_folder = path.metadata().ok()?.is_dir();
            Some(Found {
                name: path.file_name()?.to_string_lossy().into_owned(),
                is_folder,
                path,
            })
        })
        .collect()
}

fn find(query: &str, limit: usize) -> Vec<FileRow> {
    let started = Instant::now();
    let found = match query.trim().is_empty() {
        true => opened_before(),
        false => file_search::search(query, limit, &store::opened_files(), now()),
    };
    log(&format!(
        "files found {} in {:?}",
        found.len(),
        started.elapsed()
    ));
    found.into_iter().map(FileRow::new).collect()
}

impl Palette {
    pub(super) fn finder(&self) -> Option<&Finder> {
        match &self.page {
            Page::Files(finder) => Some(finder),
            Page::List | Page::Emoji(_) | Page::History(_) | Page::Snippets(_) => None,
        }
    }

    fn finder_mut(&mut self) -> Option<&mut Finder> {
        match &mut self.page {
            Page::Files(finder) => Some(finder),
            Page::List | Page::Emoji(_) | Page::History(_) | Page::Snippets(_) => None,
        }
    }

    /// Catch up with the disk while the launcher is open, and list what that finds.
    pub(super) fn follow_files(&mut self, cx: &mut Context<Self>) {
        let news = file_search::refresh(Pace::Now);
        cx.spawn(async move |this, cx| {
            while news.recv().await.is_ok() {
                let listed = this.update(cx, |this, cx| match this.page {
                    Page::Files(_) => this.find_files(true, cx),
                    Page::List | Page::Emoji(_) | Page::History(_) | Page::Snippets(_) => {
                        this.refilter(cx, true);
                    }
                });
                if listed.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// The files for the list's search, as rows under the apps'.
    pub(super) fn list_files(&mut self) {
        self.files = match self.query.trim().chars().count() < SHORTEST {
            true => Vec::new(),
            false => find(&self.query, FEW),
        };
        self.files.truncate(FEW);
        self.rows.extend((0..self.files.len()).map(|index| Row {
            section: Section::Files,
            index,
        }));
    }

    /// Turn to the page, searching for `query` and on the file `id` if it finds it.
    pub(super) fn show_files(&mut self, query: String, id: Option<String>, cx: &mut Context<Self>) {
        self.panel = None;
        self.assign = None;
        self.page = Page::Files(Box::new(Finder {
            query,
            rows: Vec::new(),
            selected: 0,
            scroll: UniformListScrollHandle::new(),
        }));
        self.find_files(false, cx);
        if let Some(finder) = self.finder_mut()
            && let Some(at) = id.and_then(|id| finder.position(&id))
        {
            finder.select(at);
        }
    }

    /// Search again, keeping the selected file with `hold`.
    fn find_files(&mut self, hold: bool, cx: &mut Context<Self>) {
        let Some(finder) = self.finder_mut() else {
            return;
        };
        let held = (finder.chosen().filter(|_| hold)).map(|row| row.entry.id.clone());
        finder.rows = find(&finder.query, LISTED);
        let at = held.and_then(|id| finder.position(&id)).unwrap_or(0);
        finder.select(at);
        if let Some(panel) = &self.panel
            && self.position(&panel.id).is_none()
        {
            self.panel = None;
        }
        cx.notify();
    }

    /// Back to the list with the page's search, as Tab came.
    fn leave_files(&mut self, cx: &mut Context<Self>) {
        self.panel = None;
        let query = self.finder().map(|finder| finder.query.clone());
        self.leave_page(cx);
        self.query = query.unwrap_or_default();
        self.refilter(cx, false);
    }

    /// The file in row `at` of what is shown, if it is one.
    pub(super) fn file_at(&self, at: usize) -> Option<&FileRow> {
        match self.finder() {
            Some(finder) => finder.rows.get(at),
            None => {
                let row = self.rows.get(at)?;
                (row.section == Section::Files).then(|| self.files.get(row.index))?
            }
        }
    }

    /// Open the file as a double-click would, and fold.
    pub(super) fn open_file(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(path) = self.file_at(at).and_then(|row| row.entry.path.clone()) else {
            return;
        };
        store::record_file(&id_of(&path), now());
        os::launch::open_file(path);
        self.fold(cx, false);
    }

    /// Whether Tab turns to the page: there is something typed that files are searched for.
    pub(super) fn can_show_files(&self) -> bool {
        !self.query.trim().is_empty() && !self.is_answer(self.selected)
    }

    /// Turn to the page on the file at `at` in the list.
    pub(super) fn preview_file(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.finder().is_some() {
            return;
        }
        let id = self.file_at(at).map(|row| row.entry.id.clone());
        self.show_files(self.query.clone(), id, cx);
    }

    /// Put the file itself on the clipboard, to paste into a folder or a message.
    pub(super) fn copy_file(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(path) = self.file_at(at).and_then(|row| row.entry.path.clone()) else {
            return;
        };
        std::thread::Builder::new()
            .name("breve-copy-file".into())
            .spawn(move || {
                if !paste::put(&paste::Data::Files(vec![path])) {
                    eprintln!("breve: could not copy the file");
                }
            })
            .log_err();
        self.fold(cx, true);
    }

    /// Search no more in the folder the file is in, or in the folder itself. The settings take it
    /// back.
    pub(super) fn leave_folder_out(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(row) = self.file_at(at) else {
            return;
        };
        let path = row.entry.path.as_deref();
        let folder = match row.is_folder {
            true => path,
            false => path.and_then(Path::parent),
        };
        let Some(folder) = folder.map(Path::to_path_buf) else {
            return;
        };
        file_search::change_places(|places| {
            places.leave_out(&folder, file_search::home().as_deref())
        });
        self.follow_files(cx);
    }

    /// Ask for the icons of the list's files in `items`.
    pub(super) fn fetch_file_icons(&mut self, items: Range<usize>, cx: &mut Context<Self>) {
        let shown = (self.items.get(items).unwrap_or(&[]).iter()).filter_map(|item| match item {
            Item::Row(at) => self.file_at(*at),
            Item::Header(_) => None,
        });
        let files: Vec<_> = shown.filter_map(FileRow::look).collect();
        if !files.is_empty() {
            let size = self.icon_size();
            (self.looks).want(files, size, None, cx, |palette: &mut Self| {
                &mut palette.looks
            });
        }
    }

    fn icon_size(&self) -> i32 {
        (ICON * self.scale).round() as i32
    }

    pub(super) fn on_files_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panel.is_some() {
            return self.on_panel_key(event, window, cx);
        }
        let Some(finder) = self.finder_mut() else {
            return;
        };
        let key = &event.keystroke;
        let (ctrl, alt, shift) = (
            key.modifiers.control,
            key.modifiers.alt,
            key.modifiers.shift,
        );
        let command = ctrl || alt || key.modifiers.platform;
        let altgr = ctrl && alt && !key.modifiers.platform;
        cx.stop_propagation();
        let at = finder.selected;
        let to = match key.key.as_str() {
            "escape" => return self.leave_files(cx),
            "tab" if shift => return self.leave_files(cx),
            "enter" if ctrl => return self.open_location(at, cx),
            "enter" => return self.open_file(at, cx),
            "k" if ctrl && !alt => return self.open_panel(at, cx),
            "o" if ctrl && !alt => return self.open_location(at, cx),
            "c" if ctrl && shift => return self.copy_path(at, cx),
            "c" if ctrl && !alt => return self.copy_file(at, cx),
            "up" => Some(at.saturating_sub(1)),
            "down" => Some(at + 1),
            "p" if ctrl && !alt => Some(at.saturating_sub(1)),
            "n" if ctrl && !alt => Some(at + 1),
            "pageup" => Some(at.saturating_sub(view::ROWS)),
            "pagedown" => Some(at + view::ROWS),
            "home" => Some(0),
            "end" => Some(usize::MAX),
            "backspace" => {
                finder.query.pop();
                None
            }
            // GPUI names the space key and gives it no typed character.
            "space" if !command => {
                finder.query.push(' ');
                None
            }
            _ => match key.key_char.as_deref() {
                Some(typed) if (!command || altgr) && !typed.chars().any(char::is_control) => {
                    finder.query.push_str(typed);
                    None
                }
                _ => return,
            },
        };
        match to {
            Some(to) => {
                finder.select(to);
                cx.notify();
            }
            None => self.find_files(false, cx),
        }
    }
}
