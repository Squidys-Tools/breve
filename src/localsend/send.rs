//! Sending: offer the files, wait for the other person to take them, then send each it took.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use async_channel::{Receiver, Sender};

use super::connection::{Client, Stop, Wait, tell};
use super::identity::{Identity, SYSTEM, computer_name};
use super::search::Found;
use crate::log;
use crate::log::LogErr;
use model::download::Ticker;
use model::localsend::{Answer, Me, Offered, Session, WITHDRAW, answer, offer, offer_path};

const CONNECT: Duration = Duration::from_secs(5);
/// The other person may take their time to look at their phone.
const ASK: Wait = Wait {
    connect: CONNECT,
    answer: None,
};
const UPLOAD: Wait = Wait {
    connect: CONNECT,
    answer: Some(Duration::from_secs(60)),
};
const PIECE: usize = 256 * 1024;
const BROKE_OFF: &str = "It was cancelled there, or the connection was lost";

pub enum Event {
    /// They took the files, and this much of them is through.
    Progress(f32),
    Done(Outcome),
}

pub enum Outcome {
    /// How many files went, out of how many.
    Sent {
        took: usize,
        of: usize,
    },
    /// The device wants its PIN first.
    Pin,
    Failed(String),
    Stopped,
}

/// Send `paths` to `to` on a thread of its own. The last event is always [`Event::Done`].
pub fn start(
    to: Found,
    paths: Vec<PathBuf>,
    pin: Option<String>,
    stop: Arc<Stop>,
) -> io::Result<Receiver<Event>> {
    let (events, heard) = async_channel::unbounded();
    thread::Builder::new()
        .name("breve-localsend".into())
        .spawn(move || {
            let outcome = match run(&to, &paths, pin.as_deref(), &stop, &events) {
                _ if stop.stopped() => Outcome::Stopped,
                Ok(outcome) => outcome,
                Err(err) => Outcome::Failed(err.to_string()),
            };
            events.try_send(Event::Done(outcome)).log_err();
        })?;
    Ok(heard)
}

/// A file to send, and what it is called there.
struct Outgoing {
    path: PathBuf,
    offered: Offered,
}

fn run(
    to: &Found,
    paths: &[PathBuf],
    pin: Option<&str>,
    stop: &Stop,
    events: &Sender<Event>,
) -> io::Result<Outcome> {
    let mut files = Vec::new();
    for path in paths {
        let name = path.file_name().unwrap_or(path.as_os_str());
        gather(path, name.to_string_lossy().into_owned(), &mut files)?;
    }
    if files.is_empty() {
        return Err(io::Error::other("There are no files in there to send"));
    }
    let identity = Identity::load()?;
    let client = Client::new(&identity, Some(to.fingerprint.clone())).map_err(io::Error::other)?;
    let offered: Vec<Offered> = files.iter().map(|file| file.offered.clone()).collect();
    let (name, fingerprint) = (computer_name(), identity.fingerprint());
    let body = offer(Me::new(&name, SYSTEM, &fingerprint), &offered)?;
    let unreachable = |_| io::Error::other("Couldn't reach it. Is LocalSend still open there?");
    let reply = (client.connect(to.host, ASK, Some(stop)))
        .map_err(unreachable)?
        .send(
            "POST",
            &offer_path(pin),
            "application/json",
            body.len() as u64,
            |out| out.write_all(&body),
        )
        .map_err(|err| {
            // The hang-up alone tells newer versions only.
            if stop.stopped() {
                tell(&client, to.host, WITHDRAW);
            }
            unreachable(err)
        })?;
    log(&format!("localsend offer answered {}", reply.status));
    match answer(&reply) {
        Answer::Accepted(session) => {
            let sent = upload(&client, to, &session, &files, stop, events);
            if sent.is_err() {
                tell(&client, to.host, &session.cancel_path());
            }
            sent
        }
        Answer::Nothing => Ok(Outcome::Sent {
            took: files.len(),
            of: files.len(),
        }),
        Answer::Pin => Ok(Outcome::Pin),
        Answer::Refused(why) => Ok(Outcome::Failed(why.into())),
    }
}

/// The files at `path`, itself or everything in it. A link in a folder isn't followed: it can lead
/// back up.
fn gather(path: &Path, name: String, files: &mut Vec<Outgoing>) -> io::Result<()> {
    let about = |err: io::Error| io::Error::new(err.kind(), format!("Couldn't read {name}: {err}"));
    let metadata = fs::metadata(path).map_err(about)?;
    if metadata.is_file() {
        files.push(Outgoing {
            path: path.to_owned(),
            offered: Offered {
                name,
                size: metadata.len(),
            },
        });
        return Ok(());
    }
    if !metadata.is_dir() {
        return Ok(());
    }
    let mut inside = (fs::read_dir(path).map_err(about)?)
        .collect::<io::Result<Vec<_>>>()
        .map_err(about)?;
    inside.sort_by_key(fs::DirEntry::file_name);
    for entry in inside {
        if !entry.file_type().map_err(about)?.is_symlink() {
            let name = format!("{name}/{}", entry.file_name().to_string_lossy());
            gather(&entry.path(), name, files)?;
        }
    }
    Ok(())
}

fn upload(
    client: &Client,
    to: &Found,
    session: &Session,
    files: &[Outgoing],
    stop: &Stop,
    events: &Sender<Event>,
) -> io::Result<Outcome> {
    let taken: Vec<(usize, &Outgoing)> = (session.files())
        .filter_map(|at| Some((at, files.get(at)?)))
        .collect();
    let total = taken.iter().map(|(_, file)| file.offered.size).sum();
    let (mut through, mut ticker) = (0, Ticker::default());
    let mut report = |more: usize| {
        through += more as u64;
        if let Some(progress) = ticker.tick(through, total) {
            events.try_send(Event::Progress(progress)).log_err();
        }
    };
    report(0);
    for (at, file) in &taken {
        let Some(path) = session.upload_path(*at) else {
            continue;
        };
        let name = &file.offered.name;
        let mut source = File::open(&file.path)
            .map_err(|err| io::Error::new(err.kind(), format!("Couldn't read {name}: {err}")))?;
        let size = file.offered.size;
        let mut changed = false;
        let reply = client
            .connect(to.host, UPLOAD, Some(stop))
            .and_then(|connection| {
                connection.send("POST", &path, "application/octet-stream", size, |out| {
                    changed = !copy(&mut source, size, out, &mut report)?;
                    if changed {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    Ok(())
                })
            });
        match reply {
            _ if changed => return Err(io::Error::other(format!("{name} changed meanwhile"))),
            Ok(reply) if (200..300).contains(&reply.status) => {}
            Ok(reply) => {
                log(&format!("localsend upload answered {}", reply.status));
                // Its session is over.
                if reply.status == 403 {
                    return Err(io::Error::other(BROKE_OFF));
                }
                return Err(io::Error::other(format!("It couldn't take {name}")));
            }
            Err(err) => {
                log(&format!("localsend upload broke: {err}"));
                return Err(io::Error::other(
                    "It was cancelled there, or the connection was lost",
                ));
            }
        }
    }
    Ok(Outcome::Sent {
        took: taken.len(),
        of: files.len(),
    })
}

/// Exactly `size` bytes, as offered. False if there weren't that many.
fn copy(
    from: &mut impl Read,
    size: u64,
    out: &mut dyn Write,
    report: &mut impl FnMut(usize),
) -> io::Result<bool> {
    let mut from = from.take(size);
    let mut piece = vec![0; PIECE];
    let mut left = size;
    while left > 0 {
        let read = from.read(&mut piece)?;
        if read == 0 {
            return Ok(false);
        }
        out.write_all(&piece[..read])?;
        left -= read as u64;
        report(read);
    }
    Ok(true)
}
