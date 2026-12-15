//! The running breve's inbox: a Unix socket in the runtime folder that another breve, started
//! later, hands its launch to. A plain launch asks to be shown; `--do` brings a command's words,
//! so a compositor's own key binding (`breve --do clipboard`) reaches the running breve. One
//! socket per exe, as Windows finds the inbox of the same exe, so a test build beside the
//! developer's own breve keeps to itself.

use std::ffi::OsString;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::command::Command;
use crate::log::{LogErr, MissingOk};
use model::clipboard::fingerprint;

const PATHS: u8 = b'P';
const SHOW: u8 = b'S';
const COMMAND: u8 = b'C';
/// What the inbox answers once it has taken a message.
const TAKEN: u8 = 1;

static INBOX: OnceLock<async_channel::Sender<Delivery>> = OnceLock::new();

#[derive(Debug, PartialEq)]
pub enum Delivery {
    Paths(Vec<PathBuf>),
    Show,
    #[expect(
        dead_code,
        reason = "nothing asks a breve on Linux to quit; shared code matches on it"
    )]
    Quit,
    Command(Command),
}

/// Give `paths` to a breve already running. False if there is none, or it didn't take them.
pub fn hand_off(paths: &[PathBuf]) -> bool {
    send(&encode(
        PATHS,
        paths.iter().map(|path| path.as_os_str().as_bytes()),
    ))
}

/// Show a breve already running this exe. False if there is none, or it didn't answer.
pub fn show() -> bool {
    send(&[SHOW])
}

/// Hand a command's `words` to a breve running this exe. False if there is none, or it didn't
/// take them.
pub fn command(words: &[String]) -> bool {
    send(&encode(COMMAND, words.iter().map(String::as_bytes)))
}

/// Open the inbox on a thread of its own.
pub fn spawn() -> async_channel::Receiver<Delivery> {
    let (tx, rx) = async_channel::unbounded();
    if INBOX.set(tx).is_err() {
        return rx;
    }
    let Some(listener) = socket().and_then(|path| listen(&path)) else {
        eprintln!("breve: no inbox: a second launch starts a breve of its own");
        return rx;
    };
    let spawned = std::thread::Builder::new()
        .name("breve-inbox".into())
        .spawn(move || run(&listener));
    spawned.log_err();
    rx
}

/// Where this exe's inbox is: the runtime folder, else the temporary one.
fn socket() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map_or_else(std::env::temp_dir, PathBuf::from);
    let tag = fingerprint(exe.as_os_str().as_bytes());
    Some(dir.join(format!("breve-{tag:016x}.sock")))
}

/// Bind the inbox, taking over a socket left by a breve that is gone.
fn listen(path: &PathBuf) -> Option<UnixListener> {
    match UnixListener::bind(path) {
        Ok(listener) => Some(listener),
        Err(err) if err.kind() == ErrorKind::AddrInUse && UnixStream::connect(path).is_err() => {
            std::fs::remove_file(path).missing_ok().log_err();
            UnixListener::bind(path).log_err()
        }
        Err(err) => {
            eprintln!("breve: inbox {}: {err}", path.display());
            None
        }
    }
}

fn run(listener: &UnixListener) {
    for stream in listener.incoming() {
        let Some(mut stream) = stream.log_err() else {
            continue;
        };
        let mut message = Vec::new();
        if stream.read_to_end(&mut message).log_err().is_none() {
            continue;
        }
        let taken = decode(&message)
            .and_then(|delivery| INBOX.get()?.try_send(delivery).log_err())
            .is_some();
        if taken {
            stream.write_all(&[TAKEN]).log_err();
        }
    }
}

/// Send `message` to this exe's inbox and wait for it to be taken.
fn send(message: &[u8]) -> bool {
    let Some(mut stream) = socket().and_then(|path| UnixStream::connect(path).ok()) else {
        return false;
    };
    let mut answer = [0];
    stream.write_all(message).is_ok()
        && stream.shutdown(std::net::Shutdown::Write).is_ok()
        && stream.read_exact(&mut answer).is_ok()
        && answer[0] == TAKEN
}

/// A marker, then each part after a NUL.
fn encode<'a>(marker: u8, parts: impl Iterator<Item = &'a [u8]>) -> Vec<u8> {
    let mut message = vec![marker];
    for part in parts {
        message.push(0);
        message.extend_from_slice(part);
    }
    message
}

fn decode(message: &[u8]) -> Option<Delivery> {
    let (&marker, rest) = message.split_first()?;
    let parts = || {
        rest.split(|&byte| byte == 0)
            .skip(1)
            .map(<[u8]>::to_vec)
            .collect::<Vec<_>>()
    };
    match marker {
        PATHS => Some(Delivery::Paths(
            parts()
                .into_iter()
                .map(|part| PathBuf::from(OsString::from_vec(part)))
                .collect(),
        )),
        SHOW => Some(Delivery::Show),
        COMMAND => {
            let words: Vec<String> = parts()
                .into_iter()
                .map(|part| String::from_utf8_lossy(&part).into_owned())
                .collect();
            Command::parse(&words).map(Delivery::Command)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_reads_back_as_it_was_sent() {
        let paths = [PathBuf::from("/home/me/a b.txt"), PathBuf::from("/tmp/c")];
        let sent = encode(PATHS, paths.iter().map(|path| path.as_os_str().as_bytes()));
        assert_eq!(decode(&sent), Some(Delivery::Paths(paths.to_vec())));
        assert_eq!(decode(&[SHOW]), Some(Delivery::Show));
        let words = ["clipboard".to_string()];
        let sent = encode(COMMAND, words.iter().map(String::as_bytes));
        assert_eq!(decode(&sent), Some(Delivery::Command(Command::Clipboard)));
        let nonsense = encode(COMMAND, [b"fly".as_slice()].into_iter());
        assert_eq!(decode(&nonsense), None);
        assert_eq!(decode(b""), None);
    }
}
