//! Now Playing's glue to MPRIS: every `org.mpris.MediaPlayer2.*` name on the session bus.
//!
//! One thread reads the players and watches the one shown (`model::sessions` picks it). Two
//! more wait on the bus, one for players coming and going, one for their properties and seeks,
//! and only wake it, as WinRT's handlers do on Windows. Button presses reach it the same way,
//! so neither the UI thread nor a GPUI handler ever waits on a player. Nothing runs between
//! signals.

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message::Type;
use zbus::proxy::CacheProperties;
use zbus::zvariant::OwnedValue;
use zbus::{MatchRule, names::BusName};

use crate::log::LogErr;
use crate::now_playing::art::{self, Art, ArtSizes};
use model::media::{Controls, Event, Status, Timeline, Track};
use model::sessions::{self, Sessions, Source};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
}

/// An event for the island and the floating player, with the track's art when the event is a
/// track.
#[derive(Clone)]
pub struct Update {
    pub event: Event,
    pub art: Option<Art>,
}

enum Wake {
    /// A player came or went.
    Players,
    /// A player's properties changed, by its unique bus name.
    Changed(String),
    /// A player jumped within its track.
    Seeked(String),
    Press(Button),
    Switch,
}

static WAKE: OnceLock<mpsc::Sender<Wake>> = OnceLock::new();

/// Watch the media players on a thread of its own.
pub fn spawn(art_size: ArtSizes) -> async_channel::Receiver<Update> {
    let (tx, rx) = async_channel::unbounded();
    let (wake, woken) = mpsc::channel();
    if WAKE.set(wake.clone()).is_err() {
        return rx;
    }
    let spawned = std::thread::Builder::new()
        .name("breve-media".into())
        .spawn(move || {
            if let Err(err) = run(&tx, &wake, &woken, art_size) {
                eprintln!("breve: no media controls: {err}");
            }
        });
    if let Err(err) = spawned {
        eprintln!("breve: could not start media controls: {err}");
    }
    rx
}

/// Ask the shown player to act; it answers with a properties signal. Never blocks.
pub fn press(button: Button) {
    wake(Wake::Press(button));
}

/// Show the next player that is playing or paused.
pub fn switch() {
    wake(Wake::Switch);
}

fn wake(what: Wake) {
    if let Some(wake) = WAKE.get() {
        wake.send(what).log_err();
    }
}

/// A player: its well-known name (its id), the unique name its signals come from, its
/// interface, and its playback as last read.
struct Player {
    name: String,
    owner: String,
    proxy: Proxy<'static>,
    status: Status,
}

/// Every player, the one shown, and what the island was last told of it.
struct Watch<'a> {
    connection: Connection,
    tx: &'a async_channel::Sender<Update>,
    art_size: ArtSizes,
    players: Vec<Player>,
    sessions: Sessions,
    shown: Option<String>,
    /// The shown track as last sent, and its art's address, so a properties signal that
    /// changed neither sends no track.
    track: Option<(Track, String)>,
    source: Option<String>,
    names: HashMap<String, String>,
}

impl Watch<'_> {
    fn send(&self, event: Event, art: Option<Art>) -> bool {
        self.tx.send_blocking(Update { event, art }).is_ok()
    }

    /// Nothing to send counts as sent.
    fn report(&self, event: Option<Event>) -> bool {
        event.is_none_or(|event| self.send(event, None))
    }

    fn shown_player(&self) -> Option<&Player> {
        let shown = self.shown.as_deref()?;
        self.players.iter().find(|player| player.name == shown)
    }

    /// Track the players there are now.
    fn reload(&mut self) {
        let Some(bus) = DBusProxy::new(&self.connection).log_err() else {
            return;
        };
        let Some(names) = bus.list_names().log_err() else {
            return;
        };
        let old = std::mem::take(&mut self.players);
        let names = names.into_iter().map(|name| name.to_string());
        for name in names.filter(|name| name.starts_with(PREFIX)) {
            let kept = old.iter().find(|player| player.name == name);
            let player = match kept {
                Some(player) => Some(Player {
                    name,
                    owner: player.owner.clone(),
                    proxy: player.proxy.clone(),
                    status: player.status,
                }),
                None => self.player(name),
            };
            self.players.extend(player);
        }
    }

    fn player(&self, name: String) -> Option<Player> {
        let bus = DBusProxy::new(&self.connection).log_err()?;
        let owner = bus
            .get_name_owner(BusName::try_from(name.as_str()).ok()?)
            .ok()?;
        let proxy = zbus::blocking::proxy::Builder::new(&self.connection)
            .destination(name.clone())
            .and_then(|builder| builder.path(PATH))
            .and_then(|builder| builder.interface(PLAYER))
            .map(|builder| builder.cache_properties(CacheProperties::No))
            .and_then(|builder| builder.build())
            .log_err()?;
        let status = status(&proxy).unwrap_or_default();
        Some(Player {
            name,
            owner: owner.to_string(),
            proxy,
            status,
        })
    }

    /// Let the rules pick the player to show and tell the island what changed. `recheck`
    /// shows the picked one afresh even if it was shown already. False once the island is gone.
    fn pick(&mut self, recheck: bool) -> bool {
        let sources = self.players.iter().map(|player| Source {
            id: player.name.clone(),
            status: player.status,
        });
        // MPRIS names no current player: the rules fall back to one playing, then paused.
        self.sessions.update(sources.collect(), None);
        let shown = self.sessions.shown().map(str::to_owned);
        let same = shown == self.shown && !recheck;
        (same || self.show(shown)) && self.tell_source()
    }

    /// Show the player named `shown` and send all about it, or that there is none.
    fn show(&mut self, shown: Option<String>) -> bool {
        self.shown = shown;
        self.track = None;
        let Some(player) = self.shown_player() else {
            self.source = None;
            return self.send(Event::Gone, None);
        };
        let proxy = player.proxy.clone();
        self.send_track(&proxy) && self.report(playback(&proxy)) && self.report(timeline(&proxy))
    }

    /// Send the shown player's track, if it is not the one last sent.
    fn send_track(&mut self, proxy: &Proxy<'static>) -> bool {
        let metadata: HashMap<String, OwnedValue> =
            proxy.get_property("Metadata").unwrap_or_default();
        let text = |key: &str| {
            let value = metadata.get(key);
            let one = value.and_then(|value| String::try_from(value.clone()).ok());
            let many = value.and_then(|value| Vec::<String>::try_from(value.clone()).ok());
            one.or_else(|| many.map(|all| all.join(", ")))
                .unwrap_or_default()
        };
        let track = Track::new(&text("xesam:title"), &text("xesam:artist"));
        let art_url = text("mpris:artUrl");
        if self.track.as_ref() == Some(&(track.clone(), art_url.clone())) {
            return true;
        }
        let art = file_path(&art_url).and_then(|path| art::read(&path, self.art_size));
        self.track = Some((track.clone(), art_url));
        self.send(Event::Track(track), art)
    }

    /// Send the shown player's app name, while there are others to switch to, when it changed.
    fn tell_source(&mut self) -> bool {
        let app = (self.shown.clone()).filter(|_| self.sessions.others());
        let source = app.map(|name| {
            let connection = self.connection.clone();
            (self.names.entry(name))
                .or_insert_with_key(|name| identity(&connection, name))
                .clone()
        });
        if source == self.source {
            return true;
        }
        self.source = source.clone();
        self.send(Event::Source(source), None)
    }
}

fn run(
    tx: &async_channel::Sender<Update>,
    wake: &mpsc::Sender<Wake>,
    woken: &mpsc::Receiver<Wake>,
    art_size: ArtSizes,
) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let players = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg0ns("org.mpris.MediaPlayer2")?
        .build();
    listen(&connection, players, wake, |_| Some(Wake::Players))?;
    // Only MPRIS players send signals from this path: their properties and their seeks.
    let changes = MatchRule::builder()
        .msg_type(Type::Signal)
        .path(PATH)?
        .build();
    listen(&connection, changes, wake, |message| {
        let header = message.header();
        let sender = header.sender()?.to_string();
        match header.member()?.as_str() {
            "PropertiesChanged" => Some(Wake::Changed(sender)),
            "Seeked" => Some(Wake::Seeked(sender)),
            _ => None,
        }
    })?;
    wake.send(Wake::Players).log_err();
    let mut watch = Watch {
        connection,
        tx,
        art_size,
        players: Vec::new(),
        sessions: Sessions::default(),
        shown: None,
        track: None,
        source: None,
        names: HashMap::new(),
    };
    while let Ok(wake_up) = woken.recv() {
        let sent = match wake_up {
            Wake::Players => {
                watch.reload();
                watch.pick(false)
            }
            Wake::Switch => {
                watch.sessions.next();
                watch.pick(false)
            }
            Wake::Changed(owner) => changed(&mut watch, &owner),
            Wake::Seeked(owner) => match watch.shown_player() {
                Some(player) if player.owner == owner => watch.report(timeline(&player.proxy)),
                Some(_) | None => true,
            },
            Wake::Press(button) => {
                if let Some(player) = watch.shown_player() {
                    let method = match button {
                        Button::Previous => "Previous",
                        Button::PlayPause => "PlayPause",
                        Button::Next => "Next",
                    };
                    player.proxy.call_method(method, &()).log_err();
                }
                true
            }
        };
        if !sent {
            break;
        }
    }
    Ok(())
}

/// A player's properties changed: its playback may change which is shown; a newly shown one is
/// reported whole, else the shown one's track, playback and position.
fn changed(watch: &mut Watch, owner: &str) -> bool {
    let Some(player) = watch.players.iter_mut().find(|p| p.owner == owner) else {
        return true;
    };
    if let Some(status) = status(&player.proxy) {
        player.status = status;
    }
    let before = watch.shown.clone();
    if !watch.pick(false) {
        return false;
    }
    match watch.shown_player() {
        Some(player) if player.owner == owner && watch.shown == before => {
            let proxy = player.proxy.clone();
            watch.send_track(&proxy)
                && watch.report(playback(&proxy))
                && watch.report(timeline(&proxy))
        }
        Some(_) | None => true,
    }
}

/// Wake the watch for every message `rule` matches, from a thread of its own.
fn listen(
    connection: &Connection,
    rule: MatchRule<'static>,
    wake: &mpsc::Sender<Wake>,
    what: impl Fn(&zbus::Message) -> Option<Wake> + Send + 'static,
) -> zbus::Result<()> {
    let messages = MessageIterator::for_match_rule(rule, connection, Some(64))?;
    let wake = wake.clone();
    std::thread::Builder::new()
        .name("breve-media-bus".into())
        .spawn(move || {
            for message in messages.flatten() {
                if let Some(what) = what(&message)
                    && wake.send(what).is_err()
                {
                    return;
                }
            }
        })?;
    Ok(())
}

fn status(proxy: &Proxy) -> Option<Status> {
    let status: String = proxy.get_property("PlaybackStatus").ok()?;
    Some(match status.as_str() {
        "Playing" => Status::Playing,
        "Paused" => Status::Paused,
        _ => Status::Idle,
    })
}

fn playback(proxy: &Proxy) -> Option<Event> {
    let at = Instant::now();
    let status = status(proxy)?;
    let can = |name: &str| proxy.get_property::<bool>(name).unwrap_or(false);
    let controls = match can("CanControl") {
        true => Controls {
            previous: can("CanGoPrevious"),
            play_pause: can("CanPlay") || can("CanPause"),
            next: can("CanGoNext"),
        },
        false => Controls::default(),
    };
    Some(Event::Playback {
        status,
        controls,
        at,
    })
}

/// Where the track is now. MPRIS counts in microseconds and never signals the position as it
/// moves, only a seek. `None` if it can't be read, so the last report stands.
fn timeline(proxy: &Proxy) -> Option<Event> {
    let micros = |value: i64| Duration::from_micros(value.max(0) as u64);
    let metadata: HashMap<String, OwnedValue> = proxy.get_property("Metadata").ok()?;
    let length = metadata.get("mpris:length").and_then(|value| {
        i64::try_from(value.clone())
            .ok()
            .or_else(|| u64::try_from(value.clone()).ok().map(|v| v as i64))
    });
    let at = Instant::now();
    let position = proxy.get_property::<i64>("Position").unwrap_or(0);
    Some(Event::Timeline(length.filter(|length| *length > 0).map(
        |length| Timeline {
            position: micros(position),
            length: micros(length),
            at,
        },
    )))
}

/// The player's own name for itself, as its root interface's `Identity` gives it.
fn identity(connection: &Connection, name: &str) -> String {
    let fallback = || sessions::app_name(name.trim_start_matches(PREFIX));
    let proxy = Proxy::new(connection, name.to_owned(), PATH, "org.mpris.MediaPlayer2");
    proxy
        .and_then(|proxy| proxy.get_property::<String>("Identity"))
        .ok()
        .filter(|identity| !identity.is_empty())
        .unwrap_or_else(fallback)
}

/// The local file a `file://` art address names. Players that give a web address are left
/// without art.
fn file_path(url: &str) -> Option<PathBuf> {
    let encoded = url.strip_prefix("file://")?;
    let bytes = encoded.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                at += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    Some(PathBuf::from(OsString::from_vec(decoded)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_art_address_is_unescaped_and_a_web_one_is_not_read() {
        let path = file_path("file:///home/me/My%20Music/caf%C3%A9.jpg");
        assert_eq!(path, Some(PathBuf::from("/home/me/My Music/café.jpg")));
        assert_eq!(file_path("https://i.scdn.co/image/ab67"), None);
    }
}
