//! Bluetooth audio coming and going, and its battery, for the glance: BlueZ on the system bus.
//! Its object manager lists the devices at start, which only sets what is known; then each
//! `PropertiesChanged` on a device (`Connected`) or its battery (`Percentage`), and a battery
//! arriving or leaving, says what changed. Nothing polls.

use std::collections::HashMap;

use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{MatchRule, Message};

use crate::log::{LogErr, log};
use model::headset::{Identity, Power, Product};

const BLUEZ: &str = "org.bluez";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
/// The Bluetooth Class of Device's major class for audio and video.
const AUDIO: u32 = 0x04;

type Properties = HashMap<String, OwnedValue>;
type Interfaces = HashMap<String, Properties>;

pub struct Seen {
    pub container: String,
    pub identity: Identity,
    pub power: Option<Power>,
    pub change: Change,
}

pub enum Change {
    Connected,
    Disconnected,
    Battery { was: Option<Power> },
}

/// What is known of one device.
#[derive(Default)]
struct Device {
    identity: Identity,
    audio: bool,
    connected: bool,
    power: Option<Power>,
}

/// Report each Bluetooth audio device's arrival, departure and battery change to `report`.
pub fn watch(report: impl Fn(Seen) + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("breve-bluetooth".into())
        .spawn(move || {
            if let Err(why) = run(&report) {
                log(&format!("no Bluetooth glance ({why})"));
            }
        });
    spawned.log_err();
}

fn run(report: &dyn Fn(Seen)) -> zbus::Result<()> {
    let connection = Connection::system()?;
    let signals = MessageIterator::for_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(BLUEZ)?
            .build(),
        &connection,
        Some(64),
    )?;
    let reply = connection.call_method(
        Some(BLUEZ),
        "/",
        Some("org.freedesktop.DBus.ObjectManager"),
        "GetManagedObjects",
        &(),
    )?;
    let objects: HashMap<OwnedObjectPath, Interfaces> = reply.body().deserialize()?;
    let mut devices: HashMap<String, Device> = HashMap::new();
    for (path, interfaces) in &objects {
        let device = devices.entry(path.to_string()).or_default();
        apply(device, interfaces);
    }
    for message in signals {
        let Some(message) = message.log_err() else {
            continue;
        };
        if let Some((path, seen)) = hear(&message, &mut devices) {
            report(Seen {
                container: path,
                ..seen
            });
        }
    }
    Ok(())
}

/// Take in what a device's interfaces say.
fn apply(device: &mut Device, interfaces: &Interfaces) {
    if let Some(properties) = interfaces.get(DEVICE) {
        read_device(device, properties);
    }
    if let Some(properties) = interfaces.get(BATTERY) {
        read_battery(device, properties);
    }
}

fn read_device(device: &mut Device, properties: &Properties) {
    let text = |name: &str| {
        properties
            .get(name)
            .and_then(|value| String::try_from(value.clone()).ok())
    };
    if let Some(name) = text("Alias").or_else(|| text("Name")) {
        device.identity.name = name;
    }
    if let Some(product) = text("Modalias").as_deref().and_then(product) {
        device.identity.product = Some(product);
    }
    if let Some(class) = properties
        .get("Class")
        .and_then(|value| u32::try_from(value).ok())
    {
        device.identity.class = Some(class);
        device.audio = (class >> 8) & 0x1f == AUDIO;
    }
    if let Some(icon) = text("Icon") {
        device.audio |= icon.starts_with("audio-");
    }
    if let Some(connected) = properties
        .get("Connected")
        .and_then(|value| bool::try_from(value).ok())
    {
        device.connected = connected;
    }
}

fn read_battery(device: &mut Device, properties: &Properties) {
    if let Some(percent) = properties
        .get("Percentage")
        .and_then(|value| u8::try_from(value).ok())
    {
        device.power = Some(Power::Single(percent.min(100)));
    }
}

/// What a signal from BlueZ changed, if it is worth a glance.
fn hear(message: &Message, devices: &mut HashMap<String, Device>) -> Option<(String, Seen)> {
    let header = message.header();
    let member = header.member()?.as_str().to_owned();
    let body = message.body();
    let (path, before) = match member.as_str() {
        "PropertiesChanged" => {
            let path = header.path()?.to_string();
            let (interface, properties, _) = body
                .deserialize::<(String, Properties, Vec<String>)>()
                .ok()?;
            let device = devices.entry(path.clone()).or_default();
            let before = (device.connected, device.power);
            match interface.as_str() {
                DEVICE => read_device(device, &properties),
                BATTERY => read_battery(device, &properties),
                _ => return None,
            }
            (path, before)
        }
        "InterfacesAdded" => {
            let (path, interfaces) = body.deserialize::<(OwnedObjectPath, Interfaces)>().ok()?;
            let path = path.to_string();
            let device = devices.entry(path.clone()).or_default();
            let before = (device.connected, device.power);
            apply(device, &interfaces);
            (path, before)
        }
        "InterfacesRemoved" => {
            let (path, gone) = body.deserialize::<(OwnedObjectPath, Vec<String>)>().ok()?;
            let path = path.to_string();
            let device = devices.get_mut(&path)?;
            let before = (device.connected, device.power);
            if gone.iter().any(|name| name == BATTERY) {
                device.power = None;
            }
            if gone.iter().any(|name| name == DEVICE) {
                device.connected = false;
            }
            (path, before)
        }
        _ => return None,
    };
    let device = devices.get(&path)?;
    let change = change(before, device)?;
    let seen = Seen {
        container: String::new(),
        identity: device.identity.clone(),
        power: device.power,
        change,
    };
    Some((path, seen))
}

/// What happened to an audio device that was `before` (connected, battery) and is now `device`.
fn change(before: (bool, Option<Power>), device: &Device) -> Option<Change> {
    if !device.audio || device.identity.name.is_empty() {
        return None;
    }
    match (before.0, device.connected) {
        (false, true) => Some(Change::Connected),
        (true, false) => Some(Change::Disconnected),
        (true, true) if before.1 != device.power => Some(Change::Battery { was: before.1 }),
        (true, true) | (false, false) => None,
    }
}

/// The product in BlueZ's `Modalias`: `bluetooth:v004Cp200Ed0100` or `usb:v054Cp0CE0d0100`.
fn product(modalias: &str) -> Option<Product> {
    let (source, ids) = modalias.split_once(':')?;
    let source = match source {
        "bluetooth" => 1,
        "usb" => 2,
        _ => return None,
    };
    let hex = |text: &str| u16::from_str_radix(text.get(..4)?, 16).ok();
    let vid = hex(ids.strip_prefix('v')?)?;
    let pid = hex(ids.get(5..)?.strip_prefix('p')?)?;
    Product::from_parts(source, vid, pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::headset::VidSource;

    #[test]
    fn a_modalias_names_the_product() {
        let airpods = product("bluetooth:v004Cp200Ed0100");
        assert_eq!(
            airpods,
            Some(Product {
                source: VidSource::Bluetooth,
                vid: 0x004c,
                pid: 0x200e
            })
        );
        assert_eq!(product("usb:v054Cp0CE0d0100").map(|p| p.pid), Some(0x0ce0));
        assert_eq!(product("pci:v8086"), None);
    }

    #[test]
    fn only_audio_devices_coming_going_or_draining_are_told() {
        let mut device = Device {
            identity: Identity {
                name: "Buds".into(),
                ..Identity::default()
            },
            audio: true,
            connected: true,
            power: Some(Power::Single(80)),
        };
        assert!(matches!(
            change((false, None), &device),
            Some(Change::Connected)
        ));
        assert!(matches!(
            change((true, Some(Power::Single(90))), &device),
            Some(Change::Battery {
                was: Some(Power::Single(90))
            })
        ));
        assert!(change((true, Some(Power::Single(80))), &device).is_none());
        device.connected = false;
        assert!(matches!(
            change((true, None), &device),
            Some(Change::Disconnected)
        ));
        device.audio = false;
        device.connected = true;
        assert!(change((false, None), &device).is_none());
    }
}
