//! Desktop notifications, for the kit and the glance. The desktop's own notification server shows
//! them and keeps no list anyone can read, so a thread watches the session bus as a monitor: each
//! `Notify` call, the server's reply naming its id, and `NotificationClosed`. The list is breve's,
//! of what arrived since it started, and a notification stays on it after its popup times out, as
//! the Action Center keeps a toast. Between messages nothing runs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::RenderImage;
use zbus::MatchRule;
use zbus::blocking::fdo::{DBusProxy, MonitoringProxy};
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::names::BusName;
use zbus::zvariant::OwnedValue;

use crate::icon;
use crate::log::{LogErr, log};
use model::launcher::{Entry, Kind, Launch};
use model::notifications::{KEPT, Notice, plain_text};

const SERVER: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// App icons, in physical pixels.
const ICON: i32 = 64;
/// Seconds from 1601, where notifications are dated from, to 1970.
const EPOCH_GAP: i64 = 11_644_473_600;
/// `NotificationClosed`'s reasons for a notification the user dismissed, or an app withdrew.
const DISMISSED: u32 = 2;
const WITHDRAWN: u32 = 3;

pub enum Event {
    /// The whole list, as read at `now` (ticks since 1601), with each app's icon.
    List {
        notices: Vec<Notice>,
        icons: HashMap<String, Arc<RenderImage>>,
        now: i64,
    },
    /// The bus refused to let breve watch it.
    #[expect(dead_code, reason = "a session bus lets its own user monitor it")]
    Denied,
}

/// What arrived, oldest first; the card's dismiss reaches it from the UI thread.
static LIST: Mutex<Vec<Notice>> = Mutex::new(Vec::new());

/// The monitoring thread; dropping this closes its connection, which ends it.
pub struct Watch(Option<Connection>);

impl Watch {
    pub fn start(events: async_channel::Sender<Event>) -> Option<Self> {
        let connection = monitor()
            .map_err(|why| log(&format!("no notifications ({why})")))
            .ok()?;
        let watched = connection.clone();
        let spawned = std::thread::Builder::new()
            .name("breve-notifications".into())
            .spawn(move || run(&watched, &events));
        if let Err(why) = spawned {
            log(&format!("no notifications: {why}"));
            return None;
        }
        Some(Watch(Some(connection)))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(connection) = self.0.take() {
            connection.close().log_err();
        }
    }
}

/// A connection of its own made a monitor of the server's traffic.
fn monitor() -> zbus::Result<Connection> {
    let connection = Connection::session()?;
    let server = DBusProxy::new(&connection)?
        .get_name_owner(BusName::try_from(SERVER)?)
        .map_err(|why| log(&format!("no notification server yet ({why})")))
        .ok();
    let mut rules = vec![
        MatchRule::builder()
            .msg_type(Type::MethodCall)
            .interface(SERVER)?
            .member("Notify")?
            .build(),
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(SERVER)?
            .member("NotificationClosed")?
            .build(),
    ];
    if let Some(server) = server {
        rules.push(
            MatchRule::builder()
                .msg_type(Type::MethodReturn)
                .sender(server.to_string())?
                .build(),
        );
    }
    MonitoringProxy::new(&connection)?.become_monitor(&rules, 0)?;
    Ok(connection)
}

type NotifyArgs = (
    String,
    u32,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, OwnedValue>,
    i32,
);

/// A `Notify` call waiting for the server's reply to name its id.
struct Pending {
    app_id: String,
    app: String,
    summary: String,
    body: String,
    icon: Option<PathBuf>,
}

fn run(connection: &Connection, events: &async_channel::Sender<Event>) {
    let mut pending: HashMap<(String, u32), Pending> = HashMap::new();
    let mut icons: HashMap<String, Arc<RenderImage>> = HashMap::new();
    send(&icons, events);
    for message in MessageIterator::from(connection) {
        let Ok(message) = message else { break };
        let header = message.header();
        let changed = match header.message_type() {
            Type::MethodCall => {
                let Ok(args) = message.body().deserialize::<NotifyArgs>() else {
                    continue;
                };
                let caller = header.sender().map(ToString::to_string).unwrap_or_default();
                let call = notify(args);
                if pending.len() > KEPT {
                    pending.clear();
                }
                pending.insert((caller, message.primary_header().serial_num().get()), call);
                false
            }
            Type::MethodReturn => {
                let key = (
                    header
                        .destination()
                        .map(ToString::to_string)
                        .unwrap_or_default(),
                    header.reply_serial().map_or(0, |serial| serial.get()),
                );
                let Some(call) = pending.remove(&key) else {
                    continue;
                };
                let Ok(id) = message.body().deserialize::<u32>() else {
                    continue;
                };
                if !icons.contains_key(&call.app_id)
                    && let Some(picture) =
                        call.icon.as_deref().and_then(|file| icon::load(file, ICON))
                {
                    icons.insert(call.app_id.clone(), picture);
                }
                arrived(id, call)
            }
            Type::Signal => match message.body().deserialize::<(u32, u32)>() {
                Ok((id, DISMISSED | WITHDRAWN)) => forget(id),
                Ok(_) | Err(_) => false,
            },
            Type::Error => false,
        };
        if changed && !send(&icons, events) {
            break;
        }
    }
}

fn notify(
    (app, _replaces, app_icon, summary, body, _actions, hints, _timeout): NotifyArgs,
) -> Pending {
    let hint = |key: &str| {
        hints
            .get(key)
            .and_then(|value| String::try_from(value.try_clone().ok()?).ok())
            .filter(|value| !value.is_empty())
    };
    let entry = hint("desktop-entry");
    let app_id = entry.clone().unwrap_or_else(|| app.clone());
    let icon = entry
        .and_then(|entry| super::apps::icon_file(&format!("{entry}.desktop"), ICON as u32))
        .or_else(|| icon_named(&app_icon));
    Pending {
        app_id,
        app,
        summary,
        body: plain_text(&body),
        icon,
    }
}

/// An `app_icon`: a theme icon's name, a path, or a `file://` address.
fn icon_named(name: &str) -> Option<PathBuf> {
    let name = name.strip_prefix("file://").unwrap_or(name);
    if name.is_empty() {
        return None;
    }
    if Path::new(name).is_absolute() {
        return Path::new(name).is_file().then(|| PathBuf::from(name));
    }
    super::apps::themed_icon(name, ICON as u32)
}

/// Listed under the server's id, in place of one it replaces.
fn arrived(id: u32, call: Pending) -> bool {
    let texts = [call.summary, call.body];
    let Some(notice) = Notice::new(id, call.app_id, call.app, &texts, now()) else {
        return false;
    };
    let Ok(mut list) = LIST.lock() else {
        return false;
    };
    list.retain(|kept| kept.id != id);
    list.push(notice);
    let over = list.len().saturating_sub(KEPT);
    list.drain(..over);
    true
}

fn forget(id: u32) -> bool {
    let Ok(mut list) = LIST.lock() else {
        return false;
    };
    let before = list.len();
    list.retain(|kept| kept.id != id);
    list.len() != before
}

/// The list to the kit; false once nothing listens.
fn send(icons: &HashMap<String, Arc<RenderImage>>, events: &async_channel::Sender<Event>) -> bool {
    let notices = LIST.lock().map(|list| list.clone()).unwrap_or_default();
    let list = Event::List {
        notices,
        icons: icons.clone(),
        now: now(),
    };
    events.try_send(list).is_ok()
}

/// Now, in 100 ns ticks since 1601, the unit notifications are dated in.
pub fn now() -> i64 {
    let since_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos() as i64 / 100);
    since_1970 + EPOCH_GAP * 10_000_000
}

/// The server shows each popup itself; breve passes nothing through it.
pub fn banners_allowed(_app_id: &str) -> bool {
    true
}

/// Off the list, and closed by the server if it still shows it. None clears the whole list.
pub fn dismiss(id: Option<u32>) {
    let closing: Vec<u32> = match LIST.lock() {
        Ok(mut list) => {
            let closing = list
                .iter()
                .map(|notice| notice.id)
                .filter(|kept| id.is_none_or(|id| id == *kept))
                .collect();
            list.retain(|kept| id.is_some_and(|id| id != kept.id));
            closing
        }
        Err(_) => return,
    };
    let spawned = std::thread::Builder::new()
        .name("breve-dismiss".into())
        .spawn(move || {
            let Some(connection) = Connection::session().log_err() else {
                return;
            };
            for id in closing {
                let closed = connection.call_method(
                    Some(SERVER),
                    PATH,
                    Some(SERVER),
                    "CloseNotification",
                    &id,
                );
                closed.log_err();
            }
        });
    spawned.log_err();
}

/// Run the app whose desktop entry sent it, when it named one.
pub fn open_app(app_id: String) {
    let Some(path) = super::apps::desktop_file(&format!("{app_id}.desktop")) else {
        return;
    };
    let entry = Entry {
        id: app_id.clone(),
        name: app_id,
        kind: Kind::App,
        path: Some(path),
        quick: Vec::new(),
    };
    super::launch::open(&entry, Launch::Normal);
}

/// Nothing is ever denied here, so there is no setting to open.
pub fn open_settings() {}
