//! What the stash's right-click menus do: a tile's acts on its file, the stack's on them all
//! (Droppy's quick actions: share, convert, zip, rename, reveal), and the kits that are on add
//! theirs as they do on the ledge.

use std::path::PathBuf;

use gpui::{Context, Window};

use super::Stash;
use crate::island::chip::menu::{KIT_IDS, kit_entries};
use crate::island::chip::{self, ACTIONS, Action};
use crate::kits::LedgeAction;
use crate::log;
use crate::log::LogErr;
use crate::os::{self, MenuEntry};
use model::ledge::{Item, Kind};

const TILE: [MenuEntry; 10] = [
    MenuEntry::Item(Action::Transform as usize, "&Transform…"),
    MenuEntry::Item(Action::Share as usize, "&Share…"),
    MenuEntry::Item(Action::LocalSend as usize, "Send with &LocalSend…"),
    MenuEntry::Item(Action::Blip as usize, "Send with &Blip…"),
    MenuEntry::Item(Action::Rename as usize, "Re&name"),
    MenuEntry::Item(Action::ShowInFolder as usize, "Show in &folder"),
    MenuEntry::Item(Action::CopyPath as usize, "Copy as &path"),
    MenuEntry::Item(Action::Compress as usize, "Compress to &ZIP file"),
    MenuEntry::Separator,
    MenuEntry::Item(Action::Remove as usize, "&Remove from stash"),
];

const STACK: [MenuEntry; 7] = [
    MenuEntry::Item(Action::Transform as usize, "&Transform…"),
    MenuEntry::Item(Action::Share as usize, "&Share all…"),
    MenuEntry::Item(Action::LocalSend as usize, "Send all with &LocalSend…"),
    MenuEntry::Item(Action::Blip as usize, "Send all with &Blip…"),
    MenuEntry::Item(Action::CopyPath as usize, "Copy as &paths"),
    MenuEntry::Separator,
    MenuEntry::Item(Action::Remove as usize, "&Clear stash"),
];

/// The lines of `menu` that suit `items`: Transform takes files only, not every system has a
/// share sheet, and not everyone has Blip.
fn suited(menu: &[MenuEntry], items: &[Item]) -> Vec<MenuEntry> {
    let files = items.iter().all(|item| item.kind == Kind::File);
    let blip = os::blip::is_installed();
    let left_out = |id: usize| {
        (id == Action::Transform as usize && !files)
            || (id == Action::Share as usize && !os::share::SHEET)
            || (id == Action::Blip as usize && !blip)
    };
    (menu.iter())
        .filter(|entry| !matches!(entry, MenuEntry::Item(id, _) if left_out(*id)))
        .cloned()
        .collect()
}

/// What a menu's choice acts on.
#[derive(Clone)]
enum Target {
    One(Item),
    All(Vec<PathBuf>),
}

impl Stash {
    /// A tile's menu: on a thread of its own, as it pumps messages.
    pub(super) fn tile_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.files.items().get(index).cloned() else {
            return;
        };
        let kits = self.kit_actions(std::slice::from_ref(&item), cx);
        let own = suited(&TILE, std::slice::from_ref(&item));
        self.menu(&own, kits, Target::One(item), window, cx);
    }

    /// The stack's menu acts on every file; with one, it is that file's menu.
    pub(super) fn stack_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.files.items();
        if items.len() == 1 {
            return self.tile_menu(0, window, cx);
        }
        let paths: Vec<PathBuf> = items.iter().map(|i| i.path.clone()).collect();
        let kits = self.kit_actions(items, cx);
        let own = suited(&STACK, items);
        self.menu(&own, kits, Target::All(paths), window, cx);
    }

    /// What the kits that are on offer for `items`.
    fn kit_actions(&self, items: &[Item], cx: &mut Context<Self>) -> Vec<(usize, LedgeAction)> {
        (self.island.upgrade())
            .map(|island| island.read(cx).kits.ledge_actions(items))
            .unwrap_or_default()
    }

    /// `own`'s lines, the kits' before its last rule, and the choice carried out.
    fn menu(
        &mut self,
        own: &[MenuEntry],
        kits: Vec<(usize, LedgeAction)>,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.menu || self.drag_out {
            return;
        }
        self.end_rename(cx);
        let last = own.len().saturating_sub(2);
        let entries: Vec<MenuEntry> = (own[..last].iter().cloned())
            .chain(kit_entries(&kits))
            .chain(own[last..].iter().cloned())
            .collect();
        let (tx, rx) = async_channel::bounded(1);
        if !chip::on_thread("breve-stash-menu", move || {
            tx.send_blocking(os::popup_menu(&entries)).log_err();
        }) {
            return;
        }
        self.menu = true;
        cx.spawn_in(window, async move |this, cx| {
            let choice = rx.recv().await.ok().flatten();
            let action = ACTIONS.into_iter().find(|a| Some(*a as usize) == choice);
            let kit = choice
                .and_then(|id| id.checked_sub(KIT_IDS))
                .and_then(|at| kits.get(at))
                .map(|(kit, action)| (*kit, action.action));
            let rename = this
                .update(cx, |this, cx| {
                    this.menu = false;
                    match (action, kit, target) {
                        (Some(Action::Rename), _, Target::One(item)) => Some(item),
                        (Some(action), _, target) => {
                            this.act(action, target, cx);
                            None
                        }
                        (None, Some((kit, action)), target) => {
                            this.kit_act(kit, action, target, cx);
                            None
                        }
                        (None, None, _) => None,
                    }
                })
                .ok()
                .flatten();
            if let Some(item) = rename {
                Self::begin_rename(this, item, cx).await;
            }
        })
        .detach();
    }

    /// Hand kit `kit`'s action `action` the target's paths, through the island.
    fn kit_act(&mut self, kit: usize, action: u8, target: Target, cx: &mut Context<Self>) {
        let paths = match target {
            Target::One(item) => vec![item.path],
            Target::All(paths) => paths,
        };
        log(&format!("stash kit {kit} action {action}"));
        if let Some(island) = self.island.upgrade() {
            island.update(cx, |island, cx| {
                island.update_kits(cx, |kits, _, cx| kits.ledge_chosen(kit, action, paths, cx));
            });
        }
    }

    /// Acts on paths, not indexes: the stash may have changed while the menu was up.
    fn act(&mut self, action: Action, target: Target, cx: &mut Context<Self>) {
        let paths = match &target {
            Target::One(item) => vec![item.path.clone()],
            Target::All(paths) => paths.clone(),
        };
        log(&format!("stash {action:?} {}", paths.len()));
        match (action, target) {
            (Action::ShowInFolder, Target::One(item)) => chip::show_in_folder(item.path),
            (Action::CopyPath, _) => chip::copy_as_paths(&paths, cx),
            (Action::Compress, Target::One(item)) => {
                chip::zip(vec![item.path], cx, |this: &mut Self, zip, cx| {
                    this.add(vec![zip], cx)
                });
            }
            (Action::Transform, _) => {
                if let Some(island) = self.island.upgrade() {
                    crate::transform::open(cx, &island, paths);
                }
            }
            (Action::Share, _) => chip::share(self.hwnd, paths, cx),
            (Action::LocalSend, _) => crate::localsend::open(cx, paths),
            (Action::Blip, _) => chip::send_with_blip(paths),
            (Action::Remove, Target::All(_)) => self.clear(cx),
            (Action::Remove, Target::One(item)) => {
                if self.files.remove_path(&item.path) {
                    self.files_changed(cx);
                    if self.files.is_empty() {
                        self.close(cx);
                    }
                }
            }
            (
                Action::ShowInFolder
                | Action::Compress
                | Action::Rename
                | Action::Extract
                | Action::NewFolder,
                _,
            ) => {}
        }
    }
}
