//! The sound server's outputs (sinks), for the sound switcher: `pactl` lists them, and says which
//! one plays, when `volume`'s `pactl subscribe` hears one come, go or change places; it switches
//! them too. PulseAudio and PipeWire's pulse server both answer it. Nothing polls.

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::{OnceLock, mpsc};

use serde::Deserialize;

use super::volume;
use crate::log::{LogErr, log};
use model::headset::Form;
use model::outputs::{Kind, Output};

/// What the switcher hears of the outputs.
pub enum Heard {
    /// The outputs there are, and the id of the one playing.
    Listed(Vec<Output>, Option<String>),
    /// The one playing is at this volume (0 to 1).
    Level { level: f32, muted: bool },
}

enum Ask {
    List,
    Play(String),
    Level,
}

static ASKS: OnceLock<mpsc::Sender<Ask>> = OnceLock::new();

/// Start the thread that lists and switches the outputs, and report what it finds.
pub fn watch(report: impl Fn(Heard) + Send + 'static) {
    let (asks, asked) = mpsc::channel();
    ASKS.set(asks).ok();
    let spawned = std::thread::Builder::new()
        .name("breve-outputs".into())
        .spawn(move || {
            for ask in asked {
                match ask {
                    Ask::List => {}
                    Ask::Play(id) => {
                        if pactl(&["set-default-sink", &id]).is_none() {
                            log(&format!("couldn't play on {id}"));
                        }
                        level(&report);
                    }
                    Ask::Level => {
                        level(&report);
                        continue;
                    }
                }
                if let Some(list) = list() {
                    let playing = pactl(&["get-default-sink"])
                        .map(|name| String::from_utf8_lossy(&name).trim().to_owned());
                    report(Heard::Listed(list, playing));
                }
            }
        });
    spawned.log_err();
    changed();
}

fn ask(ask: Ask) {
    if let Some(asks) = ASKS.get() {
        asks.send(ask).log_err();
    }
}

/// Outputs came or went, or another one plays: list them again.
pub(super) fn changed() {
    ask(Ask::List);
}

/// Play every app's sound on the output `id`.
pub fn play(id: String) {
    ask(Ask::Play(id));
}

/// Report the volume of the output playing.
pub fn ask_level() {
    ask(Ask::Level);
}

fn level(report: &impl Fn(Heard)) {
    if let Some((level, muted)) = volume::read() {
        report(Heard::Level { level, muted });
    }
}

fn pactl(args: &[&str]) -> Option<Vec<u8>> {
    let output = Command::new("pactl")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

#[derive(Deserialize)]
struct Sink {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    active_port: Option<String>,
    #[serde(default)]
    properties: HashMap<String, String>,
}

fn list() -> Option<Vec<Output>> {
    parse(&pactl(&["--format=json", "list", "sinks"])?)
}

/// `pactl --format=json list sinks`.
fn parse(json: &[u8]) -> Option<Vec<Output>> {
    let sinks: Vec<Sink> = serde_json::from_slice(json).log_err()?;
    Some(sinks.into_iter().map(output).collect())
}

fn output(sink: Sink) -> Output {
    let property = |key: &str| {
        (sink.properties.get(key))
            .map(String::as_str)
            .unwrap_or_default()
    };
    let port = sink.active_port.as_deref().unwrap_or_default();
    let kind = if property("device.bus") == "bluetooth" {
        Form::guess(&sink.description, None).into()
    } else if port.contains("hdmi") || port.contains("displayport") {
        Kind::Screen
    } else if port.contains("headphones") || property("device.form_factor").starts_with("head") {
        Kind::Headphones
    } else {
        Kind::Speaker
    };
    let battery = property("bluetooth.battery").trim_end_matches('%');
    Output {
        kind,
        battery: battery.parse().ok(),
        adapter: property("alsa.card_name").to_owned(),
        name: match sink.description.is_empty() {
            true => sink.name.clone(),
            false => sink.description.clone(),
        },
        id: sink.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = r#"[
      {"index":1,"name":"alsa_output.pci","description":"Built-in Audio","active_port":"analog-output-speaker",
       "properties":{"alsa.card_name":"HDA Intel PCH","device.bus":"pci"}},
      {"index":2,"name":"alsa_output.hdmi","description":"DELL U2723QE","active_port":"hdmi-output-0",
       "properties":{}},
      {"index":3,"name":"bluez_output.a","description":"AirPods Pro","active_port":null,
       "properties":{"device.bus":"bluetooth","bluetooth.battery":"84%"}},
      {"index":4,"name":"null"}
    ]"#;

    #[test]
    fn sinks_are_read_with_their_names_shapes_and_battery() {
        let outputs = parse(LISTED.as_bytes()).unwrap();
        let seen: Vec<_> = (outputs.iter())
            .map(|output| (output.name.as_str(), output.kind, output.battery))
            .collect();
        assert_eq!(
            seen,
            [
                ("Built-in Audio", Kind::Speaker, None),
                ("DELL U2723QE", Kind::Screen, None),
                ("AirPods Pro", Kind::Buds, Some(84)),
                ("null", Kind::Speaker, None),
            ]
        );
        assert_eq!(outputs[0].id, "alsa_output.pci");
        assert_eq!(outputs[0].adapter, "HDA Intel PCH");
    }
}
