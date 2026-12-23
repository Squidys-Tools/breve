//! A chip's right-click menu, and what its choices do: to the chip, or to the selection it is in.

use std::path::PathBuf;

use gpui::Context;

use super::{
    copy_as_paths, file_job, names, on_thread, send_with_blip, share, show_in_folder, zip,
};
use crate::island::COLLAPSE_AFTER_LEAVE;
use crate::kits::LedgeAction;
use crate::log::LogErr;
use crate::os::{self, MenuEntry};
use crate::{Island, archive, log, new_folder};
use model::archive::Verb;
use model::ledge::{Item, Kind};
use model::selection::common_parent;

/// What a chip's right-click menu offers; each is its own menu id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    ShowInFolder = 1,
    CopyPath,
    Compress,
    Remove,
    Transform,
    Share,
    /// The stash's only: renaming types into the window, and the island never takes the keys.
    Rename,
    Extract,
    NewFolder,
    LocalSend,
    Blip,
}

pub(crate) const ACTIONS: [Action; 11] = [
    Action::ShowInFolder,
    Action::CopyPath,
    Action::Compress,
    Action::Remove,
    Action::Transform,
    Action::Share,
    Action::Rename,
    Action::Extract,
    Action::NewFolder,
    Action::LocalSend,
    Action::Blip,
];

/// The menu ids of the kits' actions start here, one after another in the order offered.
pub(crate) const KIT_IDS: usize = 100;

/// The kits' actions as menu lines, after a rule.
pub(crate) fn kit_entries(actions: &[(usize, LedgeAction)]) -> Vec<MenuEntry> {
    let lines = (actions.iter().enumerate())
        .map(|(at, (_, action))| MenuEntry::Item(KIT_IDS + at, action.label));
    let rule = (!actions.is_empty()).then_some(MenuEntry::Separator);
    rule.into_iter().chain(lines).collect()
}

/// The menu for one chip, or for the selection, with the kits' actions after its own.
fn entries(items: &[Item], kits: &[(usize, LedgeAction)]) -> Vec<MenuEntry> {
    let item = |action: Action, label| MenuEntry::Item(action as usize, label);
    let mut menu = Vec::new();
    // Transform takes files only.
    if items.iter().all(|i| i.kind == Kind::File) {
        menu.push(item(Action::Transform, "&Transform…"));
    }
    if os::share::SHEET {
        menu.push(item(Action::Share, "&Share…"));
    }
    menu.push(item(Action::LocalSend, "Send with &LocalSend…"));
    if os::blip::is_installed() {
        menu.push(item(Action::Blip, "Send with &Blip…"));
    }
    match items {
        [one] => {
            menu.push(item(Action::ShowInFolder, "Show in &folder"));
            menu.push(item(Action::CopyPath, "Copy as &path"));
            menu.push(item(Action::Compress, "Compress to &ZIP file"));
            if one.is_zip() {
                menu.push(item(Action::Extract, "&Extract here"));
            }
        }
        many => {
            menu.push(item(Action::CopyPath, "Copy as &paths"));
            menu.push(item(Action::Compress, "Compress to &ZIP file"));
            let paths: Vec<PathBuf> = many.iter().map(|i| i.path.clone()).collect();
            if common_parent(&paths).is_some() {
                menu.push(item(Action::NewFolder, "&New folder with selection"));
            }
        }
    }
    menu.extend(kit_entries(kits));
    menu.push(MenuEntry::Separator);
    menu.push(item(Action::Remove, "&Remove from ledge"));
    menu
}

impl Island {
    /// Pop up the menu for the chip at `index` (for the selection, if the chip is in it) at the
    /// cursor and carry out the choice.
    ///
    /// The menu runs its own message loop, so it runs on a thread of its own (see
    /// [`os::popup_menu`]) and the choice comes back here. The open notch stays open meanwhile.
    pub(super) fn chip_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        let items = self.ledge.targets(index);
        if items.is_empty() || self.chip_menu || self.drag_out {
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        let kits = self.kits.ledge_actions(&items);
        let menu = entries(&items, &kits);
        if !on_thread("breve-chip-menu", move || {
            tx.send_blocking(os::popup_menu(&menu)).log_err();
        }) {
            return;
        }
        self.chip_menu = true;
        self.collapse_generation += 1;
        cx.spawn(async move |this, cx| {
            let choice = rx.recv().await.ok().flatten();
            let action = ACTIONS.into_iter().find(|a| Some(*a as usize) == choice);
            let kit = choice
                .and_then(|id| id.checked_sub(KIT_IDS))
                .and_then(|at| kits.get(at))
                .map(|(kit, action)| (*kit, action.action));
            this.update(cx, |this, cx| {
                this.chip_menu = false;
                if let Some(action) = action {
                    this.chip_action(action, items, cx);
                } else if let Some((kit, action)) = kit {
                    let paths = items.into_iter().map(|item| item.path).collect();
                    log(&format!("chip kit {kit} action {action}"));
                    this.update_kits(cx, |kits, _, cx| kits.ledge_chosen(kit, action, paths, cx));
                }
                this.schedule_collapse(COLLAPSE_AFTER_LEAVE, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Acts on the chips' paths, not their indexes: the ledge may have changed while the menu
    /// was up.
    fn chip_action(&mut self, action: Action, items: Vec<Item>, cx: &mut Context<Self>) {
        let name = names(&items);
        log(&format!("chip {action:?} {name}"));
        let paths: Vec<PathBuf> = items.into_iter().map(|i| i.path).collect();
        match action {
            Action::ShowInFolder => {
                if let Some(first) = paths.into_iter().next() {
                    show_in_folder(first);
                }
            }
            Action::CopyPath => copy_as_paths(&paths, cx),
            Action::Compress => zip(paths, cx, |this: &mut Self, zip, cx| {
                this.add_paths(vec![zip], cx);
            }),
            Action::Extract => {
                if let Some(zip) = paths.into_iter().next() {
                    let job = move |watch: &mut archive::Watch| archive::extract(&zip, watch);
                    archive::job::run(
                        Verb::Extract,
                        name,
                        job,
                        cx,
                        |this: &mut Self, folder, cx| {
                            this.add_paths(vec![folder], cx);
                        },
                    );
                }
            }
            Action::NewFolder => {
                let moved = paths.clone();
                let job = move || new_folder::gather(&paths);
                file_job(
                    "move into a new folder",
                    name,
                    job,
                    cx,
                    move |this, folder, cx| {
                        for path in &moved {
                            this.ledge.remove_path(path);
                        }
                        this.add_paths(vec![folder], cx);
                    },
                );
            }
            Action::Transform => {
                let island = cx.entity();
                crate::transform::open(cx, &island, paths);
            }
            Action::Share => share(self.hwnd, paths, cx),
            Action::LocalSend => crate::localsend::open(cx, paths),
            Action::Blip => send_with_blip(paths),
            Action::Remove => {
                let mut removed = false;
                for path in &paths {
                    removed |= self.ledge.remove_path(path);
                }
                if removed {
                    self.ledge_changed(cx);
                }
            }
            Action::Rename => {}
        }
    }
}
