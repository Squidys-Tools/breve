//! The battery and the power saver, for the HUD: UPower's display device and power-profiles-daemon,
//! on the system bus, each followed by its `PropertiesChanged` on a thread of its own. Each
//! reports once at start, which only sets the HUD's baseline. Nothing polls.

use std::collections::HashMap;

use zbus::blocking::{Connection, MessageIterator, Proxy, proxy::Builder};
use zbus::message::Type;
use zbus::proxy::CacheProperties;
use zbus::zvariant::OwnedValue;
use zbus::{MatchRule, Message};

use crate::log::{LogErr, log};
use model::hud::{Power, Saver};

const UPOWER: &str = "org.freedesktop.UPower";
const DISPLAY: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const PROFILES: &str = "net.hadess.PowerProfiles";
const PROFILES_PATH: &str = "/net/hadess/PowerProfiles";
/// UPower's battery device type.
const BATTERY: u32 = 2;

pub enum Reading {
    Power(Power),
    Saver(Saver),
}

/// Report every change of the battery and the saver to `report`. A machine without a battery
/// reports nothing.
pub fn watch(report: impl Fn(Reading) + Send + Sync + 'static) {
    let spawned = std::thread::Builder::new()
        .name("breve-battery".into())
        .spawn(move || {
            if let Err(why) = run(&report) {
                log(&format!("no battery HUD ({why})"));
            }
        });
    spawned.log_err();
}

fn run(report: &dyn Fn(Reading)) -> zbus::Result<()> {
    let connection = Connection::system()?;
    let display = uncached(&connection, UPOWER, DISPLAY, DEVICE)?;
    let present = display.get_property::<bool>("IsPresent").unwrap_or(false);
    let kind = display.get_property::<u32>("Type").unwrap_or(0);
    if !present || kind != BATTERY {
        log("no battery");
        return Ok(());
    }
    let profiles = uncached(&connection, PROFILES, PROFILES_PATH, PROFILES).ok();
    let changes = MessageIterator::for_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.DBus.Properties")?
            .member("PropertiesChanged")?
            .build(),
        &connection,
        Some(16),
    )?;
    report(Reading::Power(power(&display)?));
    if let Some(saver) = profiles.as_ref().and_then(saver) {
        report(Reading::Saver(saver));
    }
    for message in changes {
        let Some(message) = message.log_err() else {
            continue;
        };
        match changed(&message).as_deref() {
            Some(DEVICE) if message.header().path().is_some_and(|path| path == DISPLAY) => {
                if let Some(power) = power(&display).log_err() {
                    report(Reading::Power(power));
                }
            }
            Some(PROFILES) => {
                if let Some(saver) = profiles.as_ref().and_then(saver) {
                    report(Reading::Saver(saver));
                }
            }
            Some(_) | None => {}
        }
    }
    Ok(())
}

/// A proxy that asks each time: a cached one may not have heard yet the change being handled.
fn uncached<'a>(
    connection: &Connection,
    destination: &'static str,
    path: &'static str,
    interface: &'static str,
) -> zbus::Result<Proxy<'a>> {
    Builder::new(connection)
        .destination(destination)?
        .path(path)?
        .interface(interface)?
        .cache_properties(CacheProperties::No)
        .build()
}

/// The interface a `PropertiesChanged` is about.
fn changed(message: &Message) -> Option<String> {
    let body = message.body();
    let (interface, _, _) = body
        .deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
        .ok()?;
    Some(interface)
}

fn power(display: &Proxy<'_>) -> zbus::Result<Power> {
    let percent = display.get_property::<f64>("Percentage")?;
    let state = display.get_property::<u32>("State")?;
    Ok(Power {
        percent: percent.round().clamp(0.0, 100.0) as u8,
        plugged: plugged(state),
    })
}

/// UPower's states: charging, fully charged and pending charge are on the charger.
fn plugged(state: u32) -> bool {
    matches!(state, 1 | 4 | 5)
}

fn saver(profiles: &Proxy<'_>) -> Option<Saver> {
    let profile = profiles.get_property::<String>("ActiveProfile").ok()?;
    Some(Saver::EnergySaver(profile == "power-saver"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charging_full_and_pending_charge_count_as_plugged_in() {
        let on_charger: Vec<u32> = (0..=6).filter(|&state| plugged(state)).collect();
        assert_eq!(on_charger, [1, 4, 5]);
    }
}
