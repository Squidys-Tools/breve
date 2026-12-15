//! What starts the lock screen: its line in the tray icon's menu, `--do lock`, and, when switched
//! on, the system's own lock request (`loginctl lock-session`, an idle daemon's `lock` event).
//!
//! The request is opt-in. An idle daemon that already runs another locker on it would otherwise
//! have two lockers racing, and whichever the compositor takes first would win.

use std::io;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedObjectPath;

use crate::autostart::RegString;
use crate::log::LogErr;

const REQUEST: RegString<'static> = RegString::new(r"Software\breve", "LockOnRequest");
const LOGIND: &str = "org.freedesktop.login1";

/// Whether the thread that hears logind has been started; it never ends, so it never starts twice.
static LISTENING: AtomicBool = AtomicBool::new(false);

/// Lock now: `breve --lock` as a process of its own, which outlives nothing it needs from this one.
pub(crate) fn start() {
    let started = std::env::current_exe().and_then(|exe| Command::new(exe).arg("--lock").spawn());
    match started {
        // Waited for, so a locker that has ended is not left as a zombie.
        Ok(mut child) => {
            let waiting = std::thread::Builder::new()
                .name("breve-lock-wait".into())
                .spawn(move || child.wait().map(drop).log_err());
            waiting.map(drop).log_err();
        }
        Err(err) => eprintln!("breve: could not start the lock screen: {err}"),
    }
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
            if let Err(err) = hear_requests() {
                eprintln!("breve: not listening for lock requests: {err}");
                LISTENING.store(false, Ordering::Release);
            }
        });
    spawned.map(drop).log_err();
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
    let session: OwnedObjectPath = manager.call("GetSessionByPID", &(std::process::id(),))?;
    let session = Proxy::new(&bus, LOGIND, session, "org.freedesktop.login1.Session")?;
    for _lock in session.receive_signal("Lock")? {
        if is_enabled() {
            start();
        }
    }
    Ok(())
}
