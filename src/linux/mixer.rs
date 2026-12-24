//! Each app's volume, for the Audio kit: the sound server's playback streams (sink inputs), which
//! PulseAudio and PipeWire's pulse server both list through `pactl`. One thread reads
//! `pactl subscribe` and only says a stream changed; another lists them again then, reports the
//! difference, and sets volumes. Nothing polls.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use gpui::RenderImage;
use model::mixer::Session;
use serde::Deserialize;

use crate::log::{LogErr, log};

/// What pactl calls 100%.
const NORM: f32 = 65536.0;
const ICON: i32 = 48;

pub enum Event {
    Added(Session, Option<Arc<RenderImage>>),
    Changed {
        id: String,
        volume: f32,
        muted: bool,
    },
    Gone(String),
}

enum Message {
    Streams,
    Set {
        app: String,
        volume: f32,
        muted: bool,
    },
    Stop,
}

/// The watching threads; dropping this stops them.
pub struct Watch {
    messages: mpsc::Sender<Message>,
    subscribe: Mutex<Option<Child>>,
}

impl Watch {
    pub fn start(events: async_channel::Sender<Event>) -> Self {
        let (messages, received) = mpsc::channel();
        let subscribe = listen(messages.clone());
        let spawned = std::thread::Builder::new()
            .name("breve-mixer".into())
            .spawn(move || run(&received, &events));
        if let Err(why) = spawned {
            log(&format!("no audio streams: {why}"));
        }
        messages.send(Message::Streams).log_err();
        Watch {
            messages,
            subscribe: Mutex::new(subscribe),
        }
    }

    /// Set every stream of `app` (a [`Session::app`]).
    pub fn set(&self, app: &str, volume: f32, muted: bool) {
        let app = app.to_owned();
        let set = Message::Set { app, volume, muted };
        self.messages.send(set).log_err();
    }

    /// Streams aren't tied to one output here: `subscribe` already hears every change.
    pub fn refresh(&self) {}
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.messages.send(Message::Stop).log_err();
        if let Ok(mut subscribe) = self.subscribe.lock()
            && let Some(mut child) = subscribe.take()
        {
            child.kill().log_err();
            child.wait().log_err();
        }
    }
}

/// `pactl subscribe`, whose stream events become [`Message::Streams`] until it is killed.
fn listen(messages: mpsc::Sender<Message>) -> Option<Child> {
    let spawned = Command::new("pactl")
        .arg("subscribe")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(why) => {
            log(&format!("no pactl for the Audio kit ({why})"));
            return None;
        }
    };
    let output = child.stdout.take()?;
    let spawned = std::thread::Builder::new()
        .name("breve-mixer-events".into())
        .spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if line.contains(" on sink-input ") && messages.send(Message::Streams).is_err() {
                    break;
                }
            }
        });
    spawned.log_err();
    Some(child)
}

fn run(messages: &mpsc::Receiver<Message>, events: &async_channel::Sender<Event>) {
    let mut known: HashMap<String, Stream> = HashMap::new();
    while let Ok(message) = messages.recv() {
        match message {
            Message::Streams => {
                // A burst of events needs one listing.
                while let Ok(Message::Streams) = messages.try_recv() {}
                let Some(now) = streams() else { continue };
                for event in differences(&mut known, now) {
                    if events.try_send(event).is_err() {
                        return;
                    }
                }
            }
            Message::Set { app, volume, muted } => {
                for stream in known.values().filter(|stream| stream.session.app == app) {
                    set(&stream.index, volume, muted);
                }
            }
            Message::Stop => return,
        }
    }
}

/// What changed between the streams known and those listed now, which become the known ones.
fn differences(known: &mut HashMap<String, Stream>, now: Vec<Stream>) -> Vec<Event> {
    let mut events = Vec::new();
    let listed: Vec<String> = now.iter().map(|stream| stream.session.id.clone()).collect();
    known.retain(|id, _| {
        let kept = listed.contains(id);
        if !kept {
            events.push(Event::Gone(id.clone()));
        }
        kept
    });
    for stream in now {
        let session = &stream.session;
        match known.get(&session.id) {
            Some(was) if was.session == *session => {}
            Some(_) => events.push(Event::Changed {
                id: session.id.clone(),
                volume: session.volume,
                muted: session.muted,
            }),
            None => {
                let picture = stream
                    .icon
                    .as_deref()
                    .and_then(|name| super::apps::themed_icon(name, ICON as u32))
                    .and_then(|file| crate::icon::load(&file, ICON));
                events.push(Event::Added(session.clone(), picture));
            }
        }
        known.insert(session.id.clone(), stream);
    }
    events
}

fn set(index: &str, volume: f32, muted: bool) {
    let percent = format!("{}%", (volume * 100.0).round().clamp(0.0, 100.0));
    let mute = if muted { "1" } else { "0" };
    for args in [
        ["set-sink-input-volume", index, &percent],
        ["set-sink-input-mute", index, mute],
    ] {
        let status = Command::new("pactl")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if let Err(why) = status {
            log(&format!("pactl {} failed ({why})", args[0]));
        }
    }
}

struct Stream {
    index: String,
    session: Session,
    icon: Option<String>,
}

fn streams() -> Option<Vec<Stream>> {
    let output = Command::new("pactl")
        .args(["--format=json", "list", "sink-inputs"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output.status.success().then_some(())?;
    parse(&output.stdout)
}

#[derive(Deserialize)]
struct Listed {
    index: u32,
    mute: bool,
    volume: HashMap<String, Channel>,
    properties: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Channel {
    value: f32,
}

/// `pactl --format=json list sink-inputs`. Streams of one program group by its binary, as
/// Windows groups sessions by exe; the loudest channel stands for the stream's volume.
fn parse(json: &[u8]) -> Option<Vec<Stream>> {
    let listed: Vec<Listed> = serde_json::from_slice(json).log_err()?;
    let streams = listed.into_iter().map(|stream| {
        let property = |key: &str| stream.properties.get(key).filter(|value| !value.is_empty());
        let name = property("application.name")
            .or_else(|| property("media.name"))
            .cloned()
            .unwrap_or_else(|| "Unknown".to_owned());
        let app = property("application.process.binary")
            .cloned()
            .unwrap_or_else(|| name.clone());
        let level = stream
            .volume
            .values()
            .map(|channel| channel.value)
            .fold(0.0, f32::max);
        Stream {
            index: stream.index.to_string(),
            icon: property("application.icon_name").cloned(),
            session: Session {
                id: stream.index.to_string(),
                app,
                name,
                volume: (level / NORM).min(1.0),
                muted: stream.mute,
            },
        }
    });
    Some(streams.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = r#"[
      {"index":0,"sink":1,"mute":false,"corked":false,
       "volume":{"front-left":{"value":32768,"value_percent":"50%","db":"-18.06 dB"},
                 "front-right":{"value":16384,"value_percent":"25%","db":"-36.12 dB"}},
       "properties":{"application.name":"Firefox","application.process.binary":"firefox",
                     "application.icon_name":"firefox","media.name":"Video"}},
      {"index":7,"sink":1,"mute":true,
       "volume":{"mono":{"value":65536,"value_percent":"100%","db":"0.00 dB"}},
       "properties":{"media.name":"Beep"}}
    ]"#;

    #[test]
    fn streams_are_read_with_their_app_and_loudest_channel() {
        let streams = parse(LISTED.as_bytes()).unwrap();
        let first = &streams[0].session;
        assert_eq!(
            (first.app.as_str(), first.name.as_str()),
            ("firefox", "Firefox")
        );
        assert_eq!((first.volume, first.muted), (0.5, false));
        assert_eq!(streams[0].icon.as_deref(), Some("firefox"));
        let second = &streams[1].session;
        assert_eq!(
            (second.app.as_str(), second.name.as_str()),
            ("Beep", "Beep")
        );
        assert_eq!((second.volume, second.muted), (1.0, true));
    }

    #[test]
    fn a_listing_reports_what_came_changed_and_went() {
        let mut known = HashMap::new();
        let first = differences(&mut known, parse(LISTED.as_bytes()).unwrap());
        assert_eq!(first.len(), 2);
        let quieter = LISTED.replace("32768", "6553");
        let changed = differences(&mut known, parse(quieter.as_bytes()).unwrap());
        assert!(matches!(&changed[..], [Event::Changed { id, .. }] if id == "0"));
        let gone = differences(&mut known, Vec::new());
        assert_eq!(gone.len(), 2);
        assert!(gone.iter().all(|event| matches!(event, Event::Gone(_))));
    }
}
