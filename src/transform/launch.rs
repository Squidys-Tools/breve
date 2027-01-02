//! Starting a run, from the panel or without it. The panel steps aside for the result cards,
//! and comes back with a failure. A run without the panel opens its cards where the panel would
//! stand; one that can't run as asked, or fails, opens the panel with its files instead. Either
//! way the results go on the ledge, and renamed chips follow their files.

use std::io;
use std::path::PathBuf;

use crate::os::HWND;
use gpui::{App, AsyncApp, Context, Entity, WeakEntity};

use super::engines;
use super::job::{Input, Outcome, spawn};
use super::{Open, Options, Panel, State, cards};
use crate::frame::corner::MARGIN;
use crate::{Island, os};
use model::float::Rect;
use model::transform::{Action, Kind, actions};

/// A finished run's results go on the ledge, and the chips of renamed files follow them, on the
/// ledge and in the stash.
fn settle(island: &WeakEntity<Island>, outcome: Outcome, cx: &mut App) {
    let Some(island) = island.upgrade() else {
        return;
    };
    let renamed = outcome.renamed;
    let stash = island.update(cx, |island, cx| {
        if !renamed.is_empty() {
            island.follow_renames(&renamed, cx);
        }
        island.add_paths(outcome.outputs, cx);
        island.stash.clone()
    });
    if !renamed.is_empty()
        && let Some(stash) = stash
    {
        stash.update(cx, |stash, cx| stash.follow_renames(&renamed, cx));
    }
}

impl Panel {
    fn inputs(&self) -> Vec<Input> {
        (self.files.iter())
            .map(|f| Input {
                path: f.path.clone(),
                kind: f.kind,
            })
            .collect()
    }

    /// The run button's label, and whether it can run with the options as they are.
    pub fn button_label(&self, action: Action) -> (String, bool) {
        let n = self.files.len();
        let label = match action {
            Action::Rename if n == 1 => "Rename".into(),
            Action::Rename => format!("Rename {n} files"),
            Action::CombinePdf => format!("Combine {n} into PDF"),
            _ => action.label().into(),
        };
        let ready = engines::ready(action, &self.options, &self.kinds(), self.trim_range());
        (label, ready)
    }

    /// Run the chosen action on every file.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.action else { return };
        if self.running() || !self.button_label(action).1 || self.files.is_empty() {
            return;
        }
        let work = engines::work(action, &self.options, &self.paths(), self.trim_range());
        let running = match spawn(action, work, self.inputs()) {
            Ok(running) => running,
            Err(err) => {
                self.state = State::Failed(format!("Could not start: {err}"));
                return cx.notify();
            }
        };
        self.field = None;
        self.state = State::Running {
            cancel: running.cancel.clone(),
        };
        cx.notify();
        let sources = self.paths();
        let anchor = self.corner.rect();
        let hwnd = self.hwnd;
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            // The panel steps aside for the cards, where it stood.
            // Hidden first, so the focus goes back to what was under it before the cards
            // note who has it; shown again if they can't open.
            let aside = os::set_visible(HWND(hwnd as *mut _), false);
            this.update(cx, |panel, cx| panel.stepped_aside(aside, cx))
                .ok();
            let cancel = running.cancel.clone();
            let opened = cards::open(cx, anchor, action, sources, cancel).await;
            let alive = this.update(cx, |panel, cx| {
                panel.cards = opened;
                if opened.is_none() {
                    panel.come_back(false, cx);
                }
            });
            if alive.is_err() {
                return;
            }
            let result = running.next(opened, cx).await;
            this.update(cx, |panel, cx| panel.finished(result, cx)).ok();
        })
        .detach();
    }

    /// The window was hidden, where it can be: its glass stops following the screen.
    fn stepped_aside(&mut self, aside: bool, cx: &mut Context<Self>) {
        self.aside = aside;
        if aside {
            self.corner.step_aside(cx);
        }
    }

    /// Show the window again, coming up as it first did, and give it the focus if `focus`.
    fn come_back(&mut self, focus: bool, cx: &mut Context<Self>) {
        self.aside = false;
        let hwnd = self.hwnd;
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            os::set_visible(HWND(hwnd as *mut _), true);
            if focus {
                os::raise(HWND(hwnd as *mut _));
            }
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    fn finished(&mut self, result: io::Result<Outcome>, cx: &mut Context<Self>) {
        let cards = self.cards.take();
        match result {
            Ok(outcome) => {
                for (from, to) in &outcome.renamed {
                    if let Some(file) = self.files.iter_mut().find(|f| &f.path == from) {
                        file.path = to.clone();
                    }
                }
                settle(&self.island, outcome, cx);
                if let Some(cards) = cards {
                    cards.update(cx, |cards, _, cx| cards.finish(cx)).ok();
                }
                self.state = State::Ready;
                // Done: the cards have it from here. Hidden, it draws nothing that could slide out.
                if !self.aside {
                    self.corner.leave(cx);
                } else if let Some(open) = cx.try_global::<Open>() {
                    let handle: gpui::AnyWindowHandle = open.0.into();
                    cx.defer(move |cx| {
                        handle
                            .update(cx, |_, window, _| window.remove_window())
                            .ok();
                    });
                }
            }
            Err(err) => {
                if let Some(cards) = cards {
                    cards.update(cx, |cards, _, cx| cards.close(cx)).ok();
                }
                // A stop was just clicked, so the panel may take the focus back; a failure
                // can land while the user is elsewhere, so it only shows.
                let stopped = err.kind() == io::ErrorKind::Interrupted;
                self.state = if stopped {
                    State::Ready
                } else {
                    State::Failed(err.to_string())
                };
                self.come_back(stopped, cx);
            }
        }
        cx.notify();
    }
}

/// Run `action` on `paths` with `options`, without the panel. An action that doesn't suit the
/// files, or needs more than the options say (Trim's range), opens the panel on it instead.
pub fn run(
    cx: &mut App,
    island: &Entity<Island>,
    paths: Vec<PathBuf>,
    action: Action,
    mut options: Options,
) {
    let paths: Vec<PathBuf> = paths.into_iter().filter(|p| p.is_file()).collect();
    if paths.is_empty() {
        return;
    }
    let kinds: Vec<Kind> = paths.iter().map(|p| Kind::of(p)).collect();
    options.fit_to(&paths, &kinds);
    if !actions(&kinds).contains(&action) || !engines::ready(action, &options, &kinds, None) {
        return open_on(cx, island, paths, action, None);
    }
    let work = engines::work(action, &options, &paths, None);
    let inputs = (paths.iter().zip(&kinds))
        .map(|(path, &kind)| Input {
            path: path.clone(),
            kind,
        })
        .collect();
    let running = match spawn(action, work, inputs) {
        Ok(running) => running,
        Err(err) => {
            let failed = format!("Could not start: {err}");
            return open_on(cx, island, paths, action, Some(failed));
        }
    };
    let island = island.downgrade();
    cx.spawn(async move |cx: &mut AsyncApp| {
        let cancel = running.cancel.clone();
        let sources = paths.clone();
        let cards = match corner() {
            Some(corner) => cards::open(cx, corner, action, sources, cancel).await,
            None => None,
        };
        let result = running.next(cards, cx).await;
        cx.update(|cx| match result {
            Ok(outcome) => {
                settle(&island, outcome, cx);
                if let Some(cards) = cards {
                    cards.update(cx, |cards, _, cx| cards.finish(cx)).ok();
                }
            }
            Err(err) => {
                if let Some(cards) = cards {
                    cards.update(cx, |cards, _, cx| cards.close(cx)).ok();
                }
                if err.kind() != io::ErrorKind::Interrupted
                    && let Some(island) = island.upgrade()
                {
                    open_on(cx, &island, paths, action, Some(err.to_string()));
                }
            }
        });
    })
    .detach();
}

/// Where the panel's bottom-right corner stands on the cursor's monitor, for the cards.
fn corner() -> Option<Rect> {
    let (_, work, scale) = os::cursor_monitor()?;
    let margin = (MARGIN * scale).round() as i32;
    Some(Rect {
        right: work.right - margin,
        bottom: work.bottom - margin,
        ..work
    })
}

/// Open the panel with `paths` and `action` picked, showing why it couldn't run if it failed.
fn open_on(
    cx: &mut App,
    island: &Entity<Island>,
    paths: Vec<PathBuf>,
    action: Action,
    failed: Option<String>,
) {
    super::open(cx, island, paths);
    let Some(handle) = cx.try_global::<Open>().map(|open| open.0) else {
        return;
    };
    handle
        .update(cx, |panel, _, cx| {
            if actions(&panel.kinds()).contains(&action) {
                panel.pick(action, cx);
            }
            if let Some(message) = failed {
                panel.state = State::Failed(message);
            }
            cx.notify();
        })
        .ok();
}
