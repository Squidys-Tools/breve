//! The tray icon as a StatusNotifierItem, which ksni serves from a thread of its own. Its menu
//! is the panel's native one, built from the same lines as the notch's menu each time it opens.
//! Without a StatusNotifierWatcher (GNOME without an extension) there is no icon, and the
//! notch's own menu still sends every event.

use std::sync::OnceLock;

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{MenuItem, StandardItem};

use super::lines::{Item, Line, WIDTH, lines};
use super::{EVENTS, TrayEvent, ledge_count, player, send, stash_count};
use crate::frame::PEEK;
use crate::{app_icon, log, os};

static HANDLE: OnceLock<Handle<Icon>> = OnceLock::new();

/// The sizes a panel picks from.
const SIDES: [u32; 5] = [16, 22, 24, 32, 48];

struct Icon;

impl ksni::Tray for Icon {
    fn id(&self) -> String {
        "breve".into()
    }

    fn title(&self) -> String {
        "Breve".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        SIDES
            .into_iter()
            .filter_map(|side| {
                let image = app_icon::rgba(side)?;
                // StatusNotifierItem's pixmaps are ARGB32 in network byte order.
                let data = image
                    .pixels()
                    .flat_map(|pixel| {
                        let [r, g, b, a] = pixel.0;
                        [a, r, g, b]
                    })
                    .collect();
                Some(ksni::Icon {
                    width: side as i32,
                    height: side as i32,
                    data,
                })
            })
            .collect()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        send(TrayEvent::Toggle);
    }

    /// Defined, so ksni reads the menu again as it opens: what it lists follows the counts.
    fn menu_about_to_show(&mut self) {}

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let lines = lines(ledge_count() > 0, stash_count() > 0, player(), 0, false);
        // The header names the app beside its icon, which the panel already shows.
        lines
            .into_iter()
            .skip_while(|line| *line != Line::Gap)
            .skip(1)
            .filter_map(|line| match line {
                Line::Header => None,
                Line::Gap => Some(MenuItem::Separator),
                Line::Item(item) => entry(item),
            })
            .collect()
    }
}

/// The line's entry. The kits' lines need the island's kits, which only the notch's menu has.
fn entry(item: Item) -> Option<MenuItem<Icon>> {
    let event = match item {
        Item::Show => TrayEvent::Show,
        Item::Stash => TrayEvent::ShowStash,
        Item::Player(_) => TrayEvent::Player,
        Item::Clipboard => TrayEvent::Clipboard(0),
        Item::Launcher => TrayEvent::Launcher(0),
        Item::Lock => TrayEvent::Lock,
        Item::Settings => TrayEvent::OpenSettings,
        Item::CheckUpdates => TrayEvent::CheckUpdates,
        Item::Update(_) => TrayEvent::Update,
        Item::Quit => TrayEvent::Quit,
        Item::Kit(_) => return None,
    };
    let entry = StandardItem {
        // DBusMenu marks the access key with `_`, Win32 with `&`.
        label: item.label().replace('&', "_"),
        activate: Box::new(move |_: &mut Icon| send(event)),
        ..Default::default()
    };
    Some(entry.into())
}

/// Show the chosen icon again: the choice changed.
pub fn set_icon(_resource: u16) {
    if let Some(handle) = HANDLE.get() {
        handle.update(|_| {});
    }
}

/// The notch's menu, centred under it: the pointer's place is the compositor's secret.
pub fn show_menu() -> bool {
    let Some((top_center, _, scale)) = os::cursor_monitor() else {
        return false;
    };
    let at = (
        top_center.0 - (WIDTH * scale / 2.0).round() as i32,
        top_center.1 + (PEEK.1 * scale).round() as i32,
    );
    send(TrayEvent::Menu { at, previous: 0 });
    true
}

/// Take the icon out of the panel. Safe to call from any thread, and more than once.
pub fn remove() {
    if let Some(handle) = HANDLE.get() {
        handle.shutdown().wait();
    }
}

pub(super) fn hold_foreground() {}

/// Start the icon. Later calls return a receiver which never fires.
pub fn spawn() -> async_channel::Receiver<TrayEvent> {
    let (tx, rx) = async_channel::unbounded();
    if EVENTS.set(tx).is_err() {
        return async_channel::bounded(1).1;
    }
    match Icon.spawn() {
        Ok(handle) => {
            if HANDLE.set(handle).is_err() {
                log("tray icon started twice");
            }
        }
        Err(err) => log(&format!("no tray icon: {err}")),
    }
    rx
}
