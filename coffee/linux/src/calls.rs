//! Calling breve up from outside: `breve-linux launcher` tells the one that is running, as a desktop's own shortcut can.

use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;
use std::{env, fs};

use crate::failure::Outcome;

/// A caller that says nothing for this long is not listened to.
const PATIENCE: Duration = Duration::from_millis(200);

fn place() -> Outcome<PathBuf> {
    let folder = env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?;
    Ok(PathBuf::from(folder).join("breve-coffee.sock"))
}

/// Tell the running breve `words`.
pub fn call(words: &str) -> Outcome<()> {
    let mut running = UnixStream::connect(place()?).map_err(|error| match error.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => "breve is not running".to_owned(),
        _ => error.to_string(),
    })?;
    Ok(running.write_all(words.as_bytes())?)
}

/// Be the one that is told. Another one already running is an error, and one that has gone is not.
pub fn listen() -> Outcome<UnixListener> {
    let place = place()?;
    if UnixStream::connect(&place).is_ok() {
        return Err("breve is already running".into());
    }
    match fs::remove_file(&place) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let listener = UnixListener::bind(place)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// What the next caller says.
pub fn hear(listener: &UnixListener) -> Option<String> {
    let (caller, _) = listener.accept().ok()?;
    let mut words = String::new();
    let heard = (caller.set_nonblocking(false))
        .and_then(|()| caller.set_read_timeout(Some(PATIENCE)))
        .and_then(|()| (&caller).take(256).read_to_string(&mut words));
    match heard {
        Ok(_) => Some(words),
        Err(error) => {
            eprintln!("breve: a caller was not understood: {error}");
            None
        }
    }
}
