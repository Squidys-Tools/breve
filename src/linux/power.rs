//! Keeping the machine awake, for the stay-awake kit: logind's inhibitor on the system bus keeps it
//! from sleeping, and with the screen kept on too, the desktop's own screensaver is asked
//! (`org.freedesktop.ScreenSaver`, which KDE, GNOME and hypridle answer). Each lasts as long as its
//! file descriptor or connection, so dropping `KeepAwake` lets the machine sleep again.

use std::io;

use zbus::blocking::Connection;
use zbus::zvariant::OwnedFd;

use crate::log::log;

const WHY: &str = "Stay Awake";

pub struct KeepAwake {
    _sleep: OwnedFd,
    /// The screensaver drops an inhibition when its connection closes.
    _screen: Option<Connection>,
}

impl KeepAwake {
    pub fn new(display: bool) -> io::Result<Self> {
        let what = if display { "sleep:idle" } else { "sleep" };
        let sleep = inhibit(what).map_err(io::Error::other)?;
        let screen = display
            .then(|| match keep_screen_on() {
                Ok(connection) => Some(connection),
                Err(why) => {
                    log(&format!("the screensaver wasn't asked to wait ({why})"));
                    None
                }
            })
            .flatten();
        Ok(KeepAwake {
            _sleep: sleep,
            _screen: screen,
        })
    }
}

fn inhibit(what: &str) -> zbus::Result<OwnedFd> {
    Connection::system()?
        .call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Inhibit",
            &(what, "breve", WHY, "block"),
        )?
        .body()
        .deserialize()
}

fn keep_screen_on() -> zbus::Result<Connection> {
    let connection = Connection::session()?;
    connection.call_method(
        Some("org.freedesktop.ScreenSaver"),
        "/org/freedesktop/ScreenSaver",
        Some("org.freedesktop.ScreenSaver"),
        "Inhibit",
        &("breve", WHY),
    )?;
    Ok(connection)
}
