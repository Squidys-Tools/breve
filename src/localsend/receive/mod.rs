//! Receiving: while its switch is on, breve answers as a LocalSend does, so a phone or another
//! computer finds this one and can send to it. Nothing comes in unasked: a panel in the corner says
//! who wants to send what (`arrival`), and what is accepted lands in the Downloads folder and on the
//! ledge. Every thread here blocks on its socket, so listening costs nothing. `listener` hears the
//! requests, `beacon` lets devices find us, `desk` holds the one transfer there can be, `landing`
//! writes the files.

mod arrival;
mod beacon;
mod desk;
mod landing;
mod listener;

use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use async_channel::Sender;
use gpui::{App, Entity};

use crate::autostart::RegString;
use crate::log::LogErr;
use crate::{Island, log};
use beacon::Beacon;
use desk::{Desk, Event};
use model::localsend::PORT;

const ENABLED: RegString<'static> = RegString::new(r"Software\breve", "LocalSendReceive");
/// How long quitting waits for a file that is coming in to be cleaned up.
const SETTLE: Duration = Duration::from_secs(3);

static EVENTS: OnceLock<Sender<Event>> = OnceLock::new();
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
/// Another app, most likely LocalSend itself, has the port.
static TAKEN: AtomicBool = AtomicBool::new(false);

struct Running {
    over: Arc<AtomicBool>,
    desk: Arc<Desk>,
    beacon: Option<Arc<Beacon>>,
    listening: JoinHandle<()>,
}

/// Off unless turned on (`LocalSendReceive` = `on`): Windows' firewall asks about an app that listens.
pub fn is_enabled() -> bool {
    ENABLED.value().as_deref() == Some("on")
}

pub fn set_enabled(on: bool) -> crate::os::Result<()> {
    if on {
        ENABLED.set("on")?;
        listen();
    } else {
        ENABLED.remove()?;
        stop();
    }
    Ok(())
}

/// It is on, but another app has the port, so nothing can come.
pub fn is_blocked() -> bool {
    TAKEN.load(Ordering::Relaxed)
}

/// Show what the listener hears, and listen if it is on.
pub(crate) fn start(cx: &mut App, island: &Entity<Island>) {
    let (events, heard) = async_channel::unbounded();
    if EVENTS.set(events).is_err() {
        return log("localsend started twice");
    }
    let island = island.downgrade();
    cx.spawn(async move |cx| {
        while let Ok(event) = heard.recv().await {
            if let Event::Over(over) = &event
                && !over.landed.is_empty()
            {
                let landed = over.landed.clone();
                (island.update(cx, |island, cx| island.add_paths(landed, cx))).ok();
            }
            cx.update(|cx| arrival::hear(event, cx));
        }
    })
    .detach();
    if is_enabled() {
        listen();
    }
}

fn listen() {
    let (Some(events), Ok(mut running)) = (EVENTS.get(), RUNNING.lock()) else {
        return;
    };
    if running.is_some() {
        return;
    }
    let bound = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT)).log_err();
    TAKEN.store(bound.is_none(), Ordering::Relaxed);
    let Some(socket) = bound else {
        return;
    };
    // Without it a phone still finds us, by asking every address there is.
    let beacon = Beacon::new().log_err().map(Arc::new);
    let over = Arc::new(AtomicBool::new(false));
    let desk = Arc::new(Desk::new(events.clone()));
    let spawned = {
        let (over, desk, beacon) = (over.clone(), desk.clone(), beacon.clone());
        thread::Builder::new()
            .name("breve-localsend".into())
            .spawn(move || {
                listener::run(&socket, desk, beacon, &over).log_err();
            })
    };
    if let Some(listening) = spawned.log_err() {
        *running = Some(Running {
            over,
            desk,
            beacon,
            listening,
        });
        log("localsend receiving");
        beacon::watch_networks();
    }
}

/// Stop listening; what is coming in is given up and cleaned up first, within a moment.
pub(crate) fn stop() {
    TAKEN.store(false, Ordering::Relaxed);
    let Some(running) = RUNNING.lock().ok().and_then(|mut running| running.take()) else {
        return;
    };
    running.over.store(true, Ordering::SeqCst);
    running.desk.settle(SETTLE);
    if let Some(beacon) = &running.beacon {
        beacon.wake();
    }
    // The listener waits for a connection, so it gets one.
    let woken = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, PORT).into(), SETTLE);
    if woken.log_err().is_some() && running.listening.join().is_err() {
        log("localsend listener panicked");
    }
    log("localsend no longer receiving");
}

/// The networks changed: call out on those there are now.
fn networks_changed() {
    if let Ok(running) = RUNNING.lock()
        && let Some(beacon) = running.as_ref().and_then(|running| running.beacon.as_ref())
    {
        beacon.join();
        beacon.call();
    }
}
