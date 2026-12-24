//! The settings page's Files section: what the launcher's file search reads. The home folder and
//! each drive have a switch; other folders are added and taken away, and so are the folders left
//! out of it all.

use std::path::{Path, PathBuf};

use gpui::{Context, Div, PathPromptOptions, ScrollEvent, div, prelude::*, px, size};

use super::controls::{LINE, PAD_Y, button, grid, pressable, row};
use super::flips::flippable;
use super::page::{Effect, State};
use crate::Island;
use crate::file_search::{self, Pace, Status};
use model::cleaner::grouped;
use model::launcher::files::Places;
use model::smooth_scroll::SmoothScroll;

/// The settings page's height while the section shows.
pub(super) const HEIGHT: f32 = 320.0;
const VIEWPORT: f32 = HEIGHT - 2.0 * PAD_Y - 2.0 * LINE;

#[derive(Default)]
pub(super) struct FilesPage {
    places: Places,
    drives: Vec<PathBuf>,
    pub scroll: SmoothScroll,
}

/// A place that can be read, and what is done about it.
enum Place<'a> {
    Home,
    Drive(&'a Path),
    /// A folder added by hand.
    Added(&'a Path),
    LeftOut(&'a Path),
}

impl State {
    pub(super) fn reload_files(&mut self) {
        self.files.places = file_search::places();
        self.files.drives = files::drives();
    }

    fn listed_places(&self) -> Vec<Place<'_>> {
        let FilesPage { places, drives, .. } = &self.files;
        let drives_read = drives.iter().map(|drive| Place::Drive(drive));
        let added = (places.added.iter())
            .filter(|place| !drives.contains(place))
            .map(|place| Place::Added(place));
        let left_out = places.left_out.iter().map(|folder| Place::LeftOut(folder));
        std::iter::once(Place::Home)
            .chain(drives_read)
            .chain(added)
            .chain(left_out)
            .collect()
    }

    /// Change what is read, here and in the index.
    fn change_places(&mut self, change: impl FnOnce(&mut Places)) -> Option<Effect> {
        file_search::change_places(change);
        self.reload_files();
        Some(Effect::ReadFiles)
    }

    pub(super) fn files_page(&self, cx: &mut Context<Island>) -> Div {
        let status = match file_search::status() {
            Status::Ready(count) => format!("{} files and folders", grouped(count as u64)),
            Status::Reading => "Reading your files\u{2026}".to_owned(),
            Status::Off => "Nothing is searched".to_owned(),
            Status::TooMany => "Too many files: choose fewer folders".to_owned(),
        };
        let add = pressable(button("files-add", "Add folder\u{2026}", false), cx, |_| {
            Some(Effect::PickFolder)
        });
        let hidden = self.files.places.hidden;
        let hidden_row = flippable("files-hidden", hidden, cx, move |state| {
            state.change_places(|places| places.hidden = !hidden)
        })
        .child(row(
            "Hidden files",
            "Search those too",
            self.switch("files-hidden", hidden),
        ));
        let read_again = pressable(button("files-read", "Read again", false), cx, |_| {
            Some(Effect::ReadFiles)
        });
        let listed = self.listed_places();
        let lines = listed.len().div_ceil(2);
        let places = (listed.into_iter().enumerate())
            .map(|(at, place)| self.place_row(at, place, cx))
            .collect();
        let viewport = div()
            .id("files-places")
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .on_scroll(cx.listener(move |island, event: &ScrollEvent, window, cx| {
                let delta = event.delta.pixel_delta(
                    window.line_height(),
                    size(window.viewport_size().width, px(VIEWPORT)),
                );
                let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
                // Up and down is the list's; sideways still turns the open notch's page.
                if dy.abs() > dx.abs() {
                    cx.stop_propagation();
                    island.update_settings(cx, |state, _| {
                        state.files.scroll.fit(lines as f32 * LINE, VIEWPORT);
                        state.files.scroll.wheel(dy);
                        Some(Effect::Redraw)
                    });
                }
            }))
            .child(
                div()
                    .relative()
                    .top(px(-self.files.scroll.offset()))
                    .child(grid(places)),
            );
        div()
            .h_full()
            .flex()
            .flex_col()
            .child(row("File search", status, read_again))
            .child(grid(vec![
                row("Search more folders", "Any folder or drive", add),
                div().child(hidden_row),
            ]))
            .child(viewport)
    }

    fn place_row(&self, at: usize, place: Place, cx: &mut Context<Island>) -> Div {
        let places = &self.files.places;
        let mut taken_away = |label: &'static str, folder: &Path| {
            let folder = folder.to_path_buf();
            pressable(div().id(("files-place", at)), cx, move |state| {
                state.change_places(|places| {
                    places.set(&folder, false);
                    places.take_back(&folder);
                })
            })
            .child(button("files-take-away", label, false))
        };
        match place {
            Place::Home => {
                let on = places.home;
                let home = file_search::home().unwrap_or_default();
                let toggle = flippable(("files-place", at), on, cx, move |state| {
                    state.change_places(|places| places.home = !on)
                });
                div().child(toggle.child(row(
                    "Home folder",
                    home.display().to_string(),
                    self.switch(("files-place", at), on),
                )))
            }
            Place::Drive(drive) => {
                let on = places.has(drive);
                let path = drive.to_path_buf();
                let toggle = flippable(("files-place", at), on, cx, move |state| {
                    state.change_places(|places| places.set(&path, !on))
                });
                let shown = drive.display().to_string();
                div().child(toggle.child(row(
                    &drive_name(drive),
                    shown,
                    self.switch(("files-place", at), on),
                )))
            }
            Place::Added(folder) => row(
                &folder_name(folder),
                folder.display().to_string(),
                taken_away("Remove", folder),
            ),
            Place::LeftOut(folder) => row(
                &format!("{}, left out", folder_name(folder)),
                folder.display().to_string(),
                taken_away("Search it", folder),
            ),
        }
    }
}

fn folder_name(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    name.to_string_lossy().into_owned()
}

fn drive_name(drive: &Path) -> String {
    match drive.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None if cfg!(windows) => {
            let letter = drive.display().to_string();
            format!("Drive {}", letter.trim_end_matches('\\'))
        }
        None => "This computer".to_owned(),
    }
}

/// Bring the index up to the disks, and the section up to it.
pub(crate) fn read_files(cx: &mut Context<Island>) {
    let news = file_search::refresh(Pace::Now);
    cx.spawn(async move |this, cx| {
        loop {
            let more = news.recv().await.is_ok();
            if this.update(cx, |_, cx| cx.notify()).is_err() || !more {
                break;
            }
        }
    })
    .detach();
}

/// Ask for folders to search, in the system's dialog.
pub(crate) fn pick_folder(cx: &mut Context<Island>) {
    let answer = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: true,
        prompt: Some("Search in".into()),
    });
    cx.spawn(async move |this, cx| {
        let chosen = match answer.await {
            Ok(Ok(Some(folders))) => folders,
            Ok(Err(err)) => return eprintln!("breve: the folder dialog failed: {err}"),
            Ok(Ok(None)) | Err(_) => return,
        };
        // Gone meanwhile, the island has nothing to show it in.
        this.update(cx, |island, cx| {
            island.update_settings(cx, |state, _| {
                state.change_places(|places| {
                    chosen.iter().for_each(|folder| places.set(folder, true));
                })
            });
        })
        .ok();
    })
    .detach();
}
