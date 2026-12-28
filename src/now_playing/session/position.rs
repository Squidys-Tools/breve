//! Where the shown session's track is, and moving it.

use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Media::Control::GlobalSystemMediaTransportControlsSession as Session;

use super::Wake;
use crate::log::LogErr;
use model::media::{Event, Timeline};

/// WinRT counts in 100 ns ticks; its clock starts in 1601.
const TICK: u64 = 100;
const UNIX_IN_TICKS: i64 = 11_644_473_600 * 10_000_000;

fn ticks(t: i64) -> Duration {
    Duration::from_nanos(t.max(0) as u64 * TICK)
}

/// Where the track is, as of when the app last said. `None` if it can't be read, so the last
/// report stands.
pub(super) fn timeline(session: &Session) -> Option<Event> {
    let props = session.GetTimelineProperties().ok()?;
    let get = || -> windows::core::Result<(i64, i64, i64, i64)> {
        let start = props.StartTime()?.Duration;
        Ok((
            start,
            props.EndTime()?.Duration,
            props.Position()?.Duration,
            props.LastUpdatedTime()?.UniversalTime,
        ))
    };
    let (start, end, position, updated) = get().ok()?;
    let now = Instant::now();
    let updated = UNIX_EPOCH + ticks(updated - UNIX_IN_TICKS);
    // A report from the future (a clock change) counts as now.
    let age = SystemTime::now()
        .duration_since(updated)
        .unwrap_or_default();
    Some(Event::Timeline((end > start).then(|| Timeline {
        position: ticks(position - start),
        length: ticks(end - start),
        at: now.checked_sub(age).unwrap_or(now),
    })))
}

/// Ask the app to go to `to`; what the player shows meanwhile. Not waited on: an app that takes
/// it reports its new position, and one that doesn't is heard as [`Wake::SeekRefused`].
pub(super) fn seek_on(
    session: &Session,
    to: Duration,
    wake: &mpsc::Sender<Wake>,
) -> windows::core::Result<Event> {
    let props = session.GetTimelineProperties()?;
    let (start, end) = (props.StartTime()?.Duration, props.EndTime()?.Duration);
    let asked = session
        .TryChangePlaybackPositionAsync(start + (to.as_nanos() / u128::from(TICK)) as i64)?;
    let wake = wake.clone();
    asked.when(move |went| {
        if !went.unwrap_or(false) {
            wake.send(Wake::SeekRefused).log_err();
        }
    })?;
    Ok(Event::Sought(Timeline {
        position: to,
        length: ticks(end - start),
        at: Instant::now(),
    }))
}
