//! Where the shown player's track is, and moving it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use zbus::blocking::Proxy;
use zbus::zvariant::{ObjectPath, OwnedValue};

use model::media::{Event, Timeline};

fn metadata(proxy: &Proxy) -> zbus::Result<HashMap<String, OwnedValue>> {
    proxy.get_property("Metadata")
}

fn length(metadata: &HashMap<String, OwnedValue>) -> Option<Duration> {
    let value = metadata.get("mpris:length")?;
    let length = i64::try_from(value.clone()).ok().or_else(|| {
        let length = u64::try_from(value.clone()).ok()?;
        i64::try_from(length).ok()
    })?;
    (length > 0).then(|| micros(length))
}

fn micros(value: i64) -> Duration {
    Duration::from_micros(value.max(0) as u64)
}

/// Where the track is now. MPRIS counts in microseconds and never signals the position as it
/// moves, only a seek. `None` if it can't be read, so the last report stands.
pub(super) fn timeline(proxy: &Proxy) -> Option<Event> {
    let metadata = metadata(proxy).ok()?;
    let at = Instant::now();
    let position = proxy.get_property::<i64>("Position").unwrap_or(0);
    Some(Event::Timeline(length(&metadata).map(|length| Timeline {
        position: micros(position),
        length,
        at,
    })))
}

/// Ask the player to go to `to`; what to show until it signals its new position.
pub(super) fn seek_on(proxy: &Proxy, to: Duration) -> zbus::Result<Event> {
    let metadata = metadata(proxy)?;
    let Some(length) = length(&metadata) else {
        return Ok(Event::SeekRefused);
    };
    let wanted = to.as_micros() as i64;
    let track =
        (metadata.get("mpris:trackid")).and_then(|id| ObjectPath::try_from(id.clone()).ok());
    match track {
        Some(track) => proxy.call_method("SetPosition", &(track, wanted))?,
        // Without a track to name only a step from here can be asked for.
        None => {
            let now: i64 = proxy.get_property("Position")?;
            proxy.call_method("Seek", &(wanted - now))?
        }
    };
    Ok(Event::Sought(Timeline {
        position: to,
        length,
        at: Instant::now(),
    }))
}
