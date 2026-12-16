//! Where the machine is, for the weather kit: GeoClue on the system bus, which asks the desktop's
//! agent (GNOME's, KDE's) whether breve may know, and the locale's measurement system. The position
//! call blocks: worker thread only.

use std::time::Duration;

use smol::stream::StreamExt;
use zbus::zvariant::OwnedObjectPath;
use zbus::{Connection, Proxy};

use crate::log::log;

const GEOCLUE: &str = "org.freedesktop.GeoClue2";
const CLIENT: &str = "org.freedesktop.GeoClue2.Client";
/// GeoClue's `GCLUE_ACCURACY_LEVEL_CITY`: a forecast needs no more.
const CITY: u32 = 4;
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// GeoClue refused breve, or isn't there to ask.
    Off,
    /// Allowed, but no position came in time.
    Unavailable,
}

/// The machine's position as (latitude, longitude), coarse. Blocks for up to about ten seconds.
pub fn locate() -> Result<(f64, f64), Error> {
    smol::block_on(async {
        smol::future::or(position(), async {
            smol::Timer::after(TIMEOUT).await;
            log("no position from GeoClue in time");
            Err(Error::Unavailable)
        })
        .await
    })
}

async fn position() -> Result<(f64, f64), Error> {
    let off = |why: zbus::Error| {
        log(&format!("no location ({why})"));
        Error::Off
    };
    let connection = Connection::system().await.map_err(off)?;
    let manager = Proxy::new(
        &connection,
        GEOCLUE,
        "/org/freedesktop/GeoClue2/Manager",
        "org.freedesktop.GeoClue2.Manager",
    )
    .await
    .map_err(off)?;
    let path: OwnedObjectPath = manager.call("GetClient", &()).await.map_err(off)?;
    let client = Proxy::new(&connection, GEOCLUE, path, CLIENT)
        .await
        .map_err(off)?;
    client
        .set_property("DesktopId", "breve")
        .await
        .map_err(|why| off(why.into()))?;
    client
        .set_property("RequestedAccuracyLevel", CITY)
        .await
        .map_err(|why| off(why.into()))?;
    let mut updates = client
        .receive_signal("LocationUpdated")
        .await
        .map_err(off)?;
    // A refusal by the agent comes back as Start's error.
    client.call_method("Start", &()).await.map_err(off)?;
    let found = async {
        let update = updates.next().await.ok_or(Error::Unavailable)?;
        let (_, at): (OwnedObjectPath, OwnedObjectPath) =
            update.body().deserialize().map_err(|why| {
                log(&format!("unreadable GeoClue update ({why})"));
                Error::Unavailable
            })?;
        let location = Proxy::new(
            &connection,
            GEOCLUE,
            at,
            "org.freedesktop.GeoClue2.Location",
        )
        .await
        .map_err(off)?;
        let latitude = location.get_property::<f64>("Latitude").await;
        let longitude = location.get_property::<f64>("Longitude").await;
        match (latitude, longitude) {
            (Ok(latitude), Ok(longitude)) => Ok((latitude, longitude)),
            (Err(why), _) | (_, Err(why)) => {
                log(&format!("unreadable GeoClue location ({why})"));
                Err(Error::Unavailable)
            }
        }
    }
    .await;
    if let Err(why) = client.call_method("Stop", &()).await {
        log(&format!("GeoClue didn't stop ({why})"));
    }
    found
}

/// Whether the user's locale measures in US units, so temperatures read in Fahrenheit.
pub fn us_units() -> bool {
    ["LC_ALL", "LC_MEASUREMENT", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .is_some_and(|locale| model::weather::us_units(&locale))
}

/// Linux desktops have no one page for location: nothing to open.
pub fn open_settings() -> bool {
    false
}
