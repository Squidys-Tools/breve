//! Quick convert, after Zest: a shortcut (Alt+F unless changed) reads the files selected in the
//! Explorer window in front, or on the desktop, and opens a ring of what they can become at the
//! pointer. A pick runs as a Transform job, whose result cards show it and whose results land
//! beside the originals and on the shelf. Off until turned on. With no Explorer in front, the
//! shelf's selected chips are used. The ring's rules are in `model::ring_menu`, the shortcut's
//! in `model::hotkey`, the selection is read by `win32::explorer`.

mod ring;

use std::path::PathBuf;
use std::sync::OnceLock;

use gpui::{App, AppContext, Entity, WeakEntity};

use crate::autostart::RegString;
use crate::log::LogErr;
use crate::transform::{self, Options};
use crate::win32::explorer::{self, Unread};
use crate::win32::{self, hotkey as keys};
use crate::{Island, archive, config, log};
use model::explorer::Selected;
use model::hotkey::{DEFAULT, Hotkey};
use model::ring_menu::Pick;
use model::transform::Action;

const ENABLED: RegString<'static> = RegString::new(r"Software\topsy", "QuickConvert");
const SHORTCUT: RegString<'static> = RegString::new(r"Software\topsy", "QuickConvertShortcut");

/// A press of the shortcut, read on its thread.
struct Pressed {
    /// The window in front, which gets the foreground back when the ring closes.
    front: usize,
    selected: Result<Selected, Unread>,
}

static PRESSES: OnceLock<async_channel::Sender<Pressed>> = OnceLock::new();

/// Off unless turned on (`QuickConvert` = `on`).
pub fn is_enabled() -> bool {
    ENABLED.value().as_deref() == Some("on")
}

pub fn set_enabled(on: bool) -> windows::core::Result<()> {
    if on {
        ENABLED.set("on")?;
    } else {
        ENABLED.remove()?;
    }
    arm();
    Ok(())
}

/// The shortcut, Alt+F unless changed.
pub fn shortcut() -> Hotkey {
    (SHORTCUT.value().as_deref())
        .and_then(Hotkey::parse)
        .unwrap_or(DEFAULT)
}

pub fn set_shortcut(hotkey: Hotkey) -> windows::core::Result<()> {
    if hotkey == DEFAULT {
        SHORTCUT.remove()?;
    } else {
        SHORTCUT.set(&hotkey.to_string())?;
    }
    arm();
    Ok(())
}

/// Whether the shortcut is refused because another app has it, while Quick convert is on.
pub fn taken() -> bool {
    keys::taken()
}

/// Register the shortcut while Quick convert is on, once [`start`] has run.
fn arm() {
    if PRESSES.get().is_none() || config::get().no_quick_convert {
        return;
    }
    keys::arm(is_enabled().then(shortcut), pressed);
}

/// On the shortcut's thread: what is selected now, before anything takes the foreground.
fn pressed() {
    let front = win32::foreground_window().0 as usize;
    let selected = explorer::selection(&mut |_| {});
    if let Some(presses) = PRESSES.get() {
        presses.try_send(Pressed { front, selected }).log_err();
    }
}

/// Listen for the shortcut, registered while the setting is on; `TOPSY_NO_QUICK_CONVERT` never
/// registers it.
pub fn start(cx: &mut App, island: &Entity<Island>) {
    let (tx, rx) = async_channel::unbounded();
    if PRESSES.set(tx).is_err() {
        return;
    }
    arm();
    let island = island.downgrade();
    cx.spawn(async move |cx| {
        while let Ok(pressed) = rx.recv().await {
            if cx.update(|cx| on_press(cx, &island, pressed)).is_err() {
                break;
            }
        }
    })
    .detach();
}

fn on_press(cx: &mut App, island: &WeakEntity<Island>, pressed: Pressed) {
    let Some(island) = island.upgrade() else {
        return;
    };
    let files = match pressed.selected {
        Ok(Selected::Files(files)) => files,
        // Nothing of Explorer's in front: the chips picked on the shelf, if any.
        Err(Unread::NotExplorer) => {
            let shelf = &island.read(cx).shelf;
            (shelf.items().iter().enumerate())
                .filter(|(at, _)| shelf.is_selected(*at))
                .map(|(_, item)| item.path.clone())
                .collect()
        }
        Ok(Selected::Nothing | Selected::Virtual) => Vec::new(),
        Err(Unread::Failed(err)) => {
            log(&format!("quick convert: no selection ({err})"));
            Vec::new()
        }
    };
    let files: Vec<PathBuf> = files.into_iter().filter(|file| file.is_file()).collect();
    log(&format!("quick convert {} files", files.len()));
    if !files.is_empty() {
        ring::open(cx, island.downgrade(), files, pressed.front);
    }
}

/// Run what was picked on the ring.
fn run(cx: &mut App, island: &Entity<Island>, files: Vec<PathBuf>, pick: Pick) {
    log(&format!("quick convert {pick:?}"));
    match pick {
        Pick::Convert { format, .. } => {
            let options = Options {
                convert: format,
                ..Options::default()
            };
            transform::run(cx, island, files, Action::Convert, options);
        }
        Pick::Zip => {
            let mut options = Options::default();
            if let [one] = files.as_slice()
                && let Some(stem) = one.file_stem()
            {
                options.zip_name = stem.to_string_lossy().into_owned();
            }
            transform::run(cx, island, files, Action::Zip, options);
        }
        Pick::Extract => {
            let island = island.downgrade();
            let extracting = cx.background_spawn(async move {
                (files.iter())
                    .filter_map(|zip| {
                        archive::extract(zip)
                            .map_err(|err| {
                                eprintln!("topsy: could not extract {}: {err}", zip.display())
                            })
                            .ok()
                    })
                    .collect::<Vec<_>>()
            });
            cx.spawn(async move |cx| {
                let folders = extracting.await;
                island
                    .update(cx, |island, cx| island.add_paths(folders, cx))
                    .log_err();
            })
            .detach();
        }
        Pick::More => transform::open(cx, island, files),
    }
}
