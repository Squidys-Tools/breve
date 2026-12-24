//! What starts the lock screen: its line in the tray icon's menu, `--do lock`, and, when switched
//! on, the system's own lock request (`loginctl lock-session`, an idle daemon's `lock` event).
//!
//! The request is opt-in. An idle daemon that already runs another locker on it would otherwise
//! have two lockers racing, and whichever the compositor takes first would win.

use std::collections::HashMap;
use std::io;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, Value};

use crate::autostart::RegString;
use crate::log::LogErr;

use super::UNLOCKED;

const REQUEST: RegString<'static> = RegString::new(r"Software\breve", "LockOnRequest");
const LOGIND: &str = "org.freedesktop.login1";
/// The notification urgency that doesn't time out.
const CRITICAL: u8 = 2;

/// Whether the thread that hears logind runs, so it never runs twice.
static LISTENING: AtomicBool = AtomicBool::new(false);

/// Lock now: `breve --lock` as a process of its own, which outlives nothing it needs from this one.
/// If the screen stays unlocked the user hears of it, since they may be walking away.
pub(crate) fn start() {
    let started = crate::exe::path().and_then(|exe| Command::new(exe).arg("--lock").spawn());
    match started {
        // Waited for, so a locker that has ended is not left as a zombie.
        Ok(mut child) => {
            let waiting = std::thread::Builder::new()
                .name("breve-lock-wait".into())
                .spawn(move || {
                    if child.wait().log_err().and_then(|status| status.code()) == Some(UNLOCKED) {
                        warn();
                    }
                });
            waiting.map(drop).log_err();
        }
        Err(err) => {
            eprintln!("breve: could not start the lock screen: {err}");
            std::thread::spawn(warn);
        }
    }
}

/// Say that the screen isn't locked, as a notification of the desktop's: one stays up until it is
/// read.
fn warn() {
    let notified = Connection::session().and_then(|bus| {
        bus.call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "Breve",
                0u32,
                "system-lock-screen",
                "The screen is not locked",
                "Breve couldn't lock it. GNOME and KDE take only their own lock screen.",
                Vec::<&str>::new(),
                HashMap::from([("urgency", Value::U8(CRITICAL))]),
                -1i32,
            ),
        )
    });
    notified.map(drop).log_err();
}

pub(crate) fn is_enabled() -> bool {
    REQUEST.value().as_deref() == Some("on")
}

/// Switch the lock request on or off. Off only stops answering: the thread stays, blocked on the bus.
pub(crate) fn set_enabled(on: bool) -> io::Result<()> {
    match on {
        true => {
            REQUEST.set("on")?;
            listen();
        }
        false => REQUEST.remove()?,
    }
    Ok(())
}

/// At launch: hear logind again if it was switched on.
pub(crate) fn listen_if_enabled() {
    if is_enabled() {
        listen();
    }
}

fn listen() {
    if LISTENING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("breve-lock-request".into())
        .spawn(|| {
            match hear_requests() {
                Ok(()) => eprintln!("breve: logind stopped telling of lock requests"),
                Err(err) => eprintln!("breve: not listening for lock requests: {err}"),
            }
            LISTENING.store(false, Ordering::Release);
        });
    spawned.map(drop).log_err();
}

/// The login session breve runs in. Started by systemd's user manager (a unit of the user's, or
/// autostart on some desktops) breve is in none, and the user's graphical session is meant.
fn session(bus: &Connection, manager: &Proxy) -> zbus::Result<OwnedObjectPath> {
    if let Ok(session) = manager.call("GetSessionByPID", &(std::process::id(),)) {
        return Ok(session);
    }
    // SAFETY: `getuid` always succeeds.
    let user: OwnedObjectPath = manager.call("GetUser", &(unsafe { libc::getuid() },))?;
    let user = Proxy::new(bus, LOGIND, user, "org.freedesktop.login1.User")?;
    let (id, session): (String, OwnedObjectPath) = user.get_property("Display")?;
    match id.is_empty() {
        true => Err(zbus::Error::Failure("no graphical session".to_owned())),
        false => Ok(session),
    }
}

/// Blocks on logind's `Lock` signal for this login session.
fn hear_requests() -> zbus::Result<()> {
    let bus = Connection::system()?;
    let manager = Proxy::new(
        &bus,
        LOGIND,
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )?;
    let session = session(&bus, &manager)?;
    let session = Proxy::new(&bus, LOGIND, session, "org.freedesktop.login1.Session")?;
    for _lock in session.receive_signal("Lock")? {
        if is_enabled() {
            start();
        }
    }
    Ok(())
}
