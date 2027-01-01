//! Keeping the island's ledge: parking dropped files, learning each one's kind and picture and
//! pruning the ones that went away, all off the UI thread, and saving the ledge as it changes.

use std::path::PathBuf;

use gpui::Context;

use crate::gone::is_gone;
use crate::island::chip;
use crate::{Island, icon, log, tray};
use model::ledge;

impl Island {
    /// Files can move or vanish while parked; don't keep chips for ones that have.
    ///
    /// Looking asks the disk, which can take seconds for a share that has gone away, so it
    /// happens off the UI thread and the chips are dropped when the answer comes back.
    pub(crate) fn prune_missing(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self.ledge.items().iter().map(|i| i.path.clone()).collect();
        if paths.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let gone: Vec<PathBuf> = cx
                .background_executor()
                .spawn(async move { paths.into_iter().filter(|p| is_gone(p)).collect() })
                .await;
            if gone.is_empty() {
                return;
            }
            this.update(cx, |this, cx| {
                let pruned = this.ledge.prune(|p| !gone.iter().any(|g| g == p));
                if pruned > 0 {
                    log(&format!("pruned {pruned} missing"));
                    this.ledge_changed(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn ledge_changed(&mut self, cx: &mut Context<Self>) {
        log(&format!("ledge now {}", self.ledge.len()));
        tray::set_ledge_count(self.ledge.len());
        let shown = self.ledge_visible();
        self.pager.chips.refit(self.ledge.items(), shown);
        self.forget_pictures(cx);
        self.fit_tray();
        if let Some(writer) = &self.writer {
            writer.send(ledge::serialize(self.ledge.items()));
        }
        cx.notify();
    }

    /// Free the pictures of files that are off the ledge and out of its row.
    fn forget_pictures(&mut self, cx: &mut Context<Self>) {
        let leaving = self.pager.chips.row().leaving();
        let gone: Vec<PathBuf> = (self.icons.keys())
            .filter(|path| !self.ledge.items().iter().any(|item| &item.path == *path))
            .filter(|path| !leaving.iter().any(|chip| &chip.item().path == *path))
            .cloned()
            .collect();
        let icons = gone
            .iter()
            .filter_map(|path| self.icons.remove(path))
            .collect();
        icon::forget(icons, cx);
    }

    /// Advance the row of chips, and let go of the pictures of those that are out; true while it moves.
    pub(super) fn step_chips(&mut self, dt: f32, cx: &mut Context<Self>) -> bool {
        let shown = self.ledge_visible();
        let leaving = self.pager.chips.row().leaving().len();
        let moving = self.pager.chips.step(dt, shown);
        if self.pager.chips.row().leaving().len() < leaving {
            self.forget_pictures(cx);
        }
        moving
    }

    /// Park dropped paths on the ledge; returns how many were new.
    ///
    /// Chips go up right away: telling a folder from a file asks the disk, and a dead network
    /// share could stall the UI thread for its timeout, so the stat runs in the background
    /// (chips show `Kind::Unknown` meanwhile). Answers are merged back by path, so a chip
    /// removed or cleared before they arrive stays gone.
    pub(crate) fn add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) -> usize {
        let added = self.ledge.add(paths);
        self.ledge_changed(cx);
        if added.is_empty() {
            return 0;
        }
        let count = added.len();
        let shown = self.ledge_visible();
        self.pager.chips.landed(self.ledge.len(), shown);
        self.resolve_kinds(added, cx);
        count
    }

    /// Learn whether each chip is a folder or a file, and fetch its picture, off the UI thread.
    /// Each chip updates as its answer arrives.
    fn resolve_kinds(&mut self, added: Vec<PathBuf>, cx: &mut Context<Self>) {
        let rx = icon::resolve(added, (chip::ICON * self.scale).round() as i32);
        cx.spawn(async move |this, cx| {
            while let Ok((path, is_dir, bytes, icon)) = rx.recv().await {
                let updated = this.update(cx, |this, cx| {
                    if this.ledge.resolve_kinds([(path.clone(), is_dir, bytes)]) == 0 {
                        return;
                    }
                    if let Some(icon) = icon
                        && let Some(old) = this.icons.insert(path, icon)
                    {
                        icon::forget(vec![old], cx);
                    }
                    let shown = this.ledge_visible();
                    this.pager.chips.refit(this.ledge.items(), shown);
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// The ledge was restored from disk without looking at its files: learn their kinds and
    /// drop the ones that went away while the app was off, both off the UI thread.
    pub(crate) fn settle_restored(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self.ledge.items().iter().map(|i| i.path.clone()).collect();
        if paths.is_empty() {
            return;
        }
        self.pager.chips.restore(self.ledge.items());
        self.resolve_kinds(paths, cx);
        self.prune_missing(cx);
    }
}
