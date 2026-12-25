//! Quick convert, after Zest and Tangerine: a shortcut (Alt+F unless changed) reads the files
//! selected in the Explorer window in front, or on the desktop, and opens a ring of what they can
//! become at the pointer. A pick runs as a Transform job, whose result cards show it and whose
//! results land beside the originals and on the ledge. Off until turned on. With no Explorer in
//! front, the ledge's selected chips are used. The ring's rules are in `model::ring_menu`, the
//! shortcut's in `model::hotkey`, the selection is read by `os::explorer`.

mod hub;
pub(crate) mod petal;
mod ring;

use std::path::PathBuf;
use std::sync::OnceLock;

use gpui::{App, Entity, WeakEntity};

use crate::autostart::RegString;
use crate::log::LogErr;
use crate::os::explorer::{self, Unread};
use crate::os::{self, hotkey as keys};
use crate::transform::{self, Options};
use crate::{Island, archive, config, log};
use model::archive::Verb;
use model::explorer::Selected;
use model::hotkey::{DEFAULT, Hotkey};
use model::ring_menu::Pick;
use model::transform::Action;

const ENABLED: RegString<'static> = RegString::new(r"Software\breve", "QuickConvert");
const SHORTCUT: RegString<'static> = RegString::new(r"Software\breve", "QuickConvertShortcut");

/// A press of the shortcut, read on its thread.
struct Pressed {
    /// The window in front, which gets the foreground back when the ring closes.
    front: usize,
    selected: Result<Selected, Unread>,
    /// The files last copied, for a desktop that doesn't tell what is selected.
    #[cfg(target_os = "linux")]
    copied: Vec<PathBuf>,
    /// Where the pointer is, which Wayland tells only when asked for it.
    #[cfg(target_os = "linux")]
    pointer: Option<gpui::Point<gpui::Pixels>>,
}

static PRESSES: OnceLock<async_channel::Sender<Pressed>> = OnceLock::new();

/// Off unless turned on (`QuickConvert` = `on`).
pub fn is_enabled() -> bool {
    ENABLED.value().as_deref() == Some("on")
}

pub fn set_enabled(on: bool) -> crate::os::Result<()> {
    if on {
        ENABLED.set("on")?;
    } else {
        ENABLED.remove()?;
    }
    #[cfg(target_os = "linux")]
    if on {
        os::file_menus::Entry::QuickConvert.add(&crate::exe::path()?);
    } else {
        os::file_menus::Entry::QuickConvert.remove();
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

pub fn set_shortcut(hotkey: Hotkey) -> crate::os::Result<()> {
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
    keys::taken(keys::Slot::QuickConvert)
}

/// Register the shortcut while Quick convert is on, once [`start`] has run.
fn arm() {
    if PRESSES.get().is_none() || config::get().no_quick_convert {
        return;
    }
    #[cfg(windows)]
    if is_enabled() {
        crate::backdrop::ready_petals();
    }
    keys::arm(
        keys::Slot::QuickConvert,
        is_enabled().then(shortcut),
        pressed,
    );
}

/// On the shortcut's thread: what is selected now, before anything takes the foreground.
fn pressed() {
    send(None);
}

/// Open the ring for `files`, or as the shortcut does if there are none.
pub fn ask(files: Vec<PathBuf>) {
    let spawned = std::thread::Builder::new()
        .name("breve-quick-convert".into())
        .spawn(move || send((!files.is_empty()).then_some(files)));
    spawned.log_err();
}

/// Waits for other programs: not for the UI thread.
fn send(files: Option<Vec<PathBuf>>) {
    let front = os::foreground_window().0 as usize;
    #[cfg(target_os = "linux")]
    let copied = match files {
        Some(_) => Vec::new(),
        None => explorer::copied(),
    };
    let selected = match files {
        Some(files) => Ok(Selected::Files(files)),
        None => explorer::selection(&mut |_| {}),
    };
    let pressed = Pressed {
        front,
        selected,
        #[cfg(target_os = "linux")]
        copied,
        #[cfg(target_os = "linux")]
        pointer: os::pointer::locate(),
    };
    if let Some(presses) = PRESSES.get() {
        presses.try_send(pressed).log_err();
    }
}

/// Listen for the shortcut, registered while the setting is on; `BREVE_NO_QUICK_CONVERT` never
/// registers it.
pub fn start(cx: &mut App, island: &Entity<Island>) {
    let (tx, rx) = async_channel::unbounded();
    if PRESSES.set(tx).is_err() {
        return;
    }
    arm();
    #[cfg(target_os = "linux")]
    if crate::update::STAMP.is_some()
        && is_enabled()
        && let Some(exe) = crate::exe::path().log_err()
    {
        os::file_menus::Entry::QuickConvert.refresh(&exe);
    }
    let island = island.downgrade();
    cx.spawn(async move |cx| {
        while let Ok(pressed) = rx.recv().await {
            cx.update(|cx| on_press(cx, &island, pressed));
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
        // Nothing of Explorer's in front: the chips picked on the ledge, if any.
        Err(Unread::NotExplorer) => {
            let ledge = &island.read(cx).ledge;
            let picked: Vec<PathBuf> = (ledge.items().iter().enumerate())
                .filter(|(at, _)| ledge.is_selected(*at))
                .map(|(_, item)| item.path.clone())
                .collect();
            #[cfg(target_os = "linux")]
            let picked = match picked.is_empty() {
                true => pressed.copied,
                false => picked,
            };
            picked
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
        #[cfg(target_os = "linux")]
        let place = os::monitor_under(pressed.pointer);
        #[cfg(windows)]
        let place = os::cursor_monitor();
        if let Some(place) = place {
            ring::open(cx, island.downgrade(), files, pressed.front, place);
        }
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
        Pick::Extract => island.update(cx, |_, cx| {
            for zip in files {
                let name = (zip.file_name())
                    .map_or_else(String::new, |file| file.to_string_lossy().into());
                let job = move |watch: &mut archive::Watch| archive::extract(&zip, watch);
                archive::job::run(
                    Verb::Extract,
                    name,
                    job,
                    cx,
                    |island: &mut Island, folder, cx| {
                        island.add_paths(vec![folder], cx);
                    },
                );
            }
        }),
        Pick::More => transform::open(cx, island, files),
    }
}
