//! Watching the clipboard through the compositor's data control ([`control`]), on a Wayland
//! connection and thread of breve's own: the compositor tells of each copy, so nothing polls, and no window needs the
//! focus. Each copy is read there, files before text before an image. The same connection
//! owns what breve puts on the clipboard (`paste`), and serves it to whoever pastes.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, PipeReader, Read};
use std::os::fd::{AsFd, AsRawFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, mpsc};

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};

use self::control::{Control, Offer};
use super::file_path;
use super::shortcuts::{self, Shortcut};
use crate::log::LogErr;
use model::clipboard::{Content, fingerprint};
use model::dib;

mod control;

/// Offered beside what breve puts on the clipboard, so the watcher knows its own copies.
pub(super) const OURS: &str = "application/x-breve";
const TEXT: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
    "TEXT",
];
/// KDE's password managers mark a copy with this, holding `secret`.
const PASSWORD: &str = "x-kde-passwordManagerHint";
/// How long an app may take to start sending a copy before it is skipped.
const PATIENCE_MS: i32 = 2000;
/// The most a copy may be: an 8K screenshot fits even uncompressed.
const MAX_COPY: usize = 256 << 20;

pub struct Copy {
    pub content: Content,
    pub pixels: Option<dib::Rgba>,
    pub app: Option<PathBuf>,
}

struct Handlers {
    copy: Box<dyn Fn(Copy) + Send + Sync>,
}

static HANDLERS: OnceLock<Handlers> = OnceLock::new();
static WAYLAND: OnceLock<Option<Wayland>> = OnceLock::new();
static CLAIM: OnceLock<File> = OnceLock::new();

/// Off while the user has clipboard history turned off: copies are not even read.
pub static WATCHING: AtomicBool = AtomicBool::new(true);

/// What another thread needs to put something on the clipboard.
pub(super) struct Wayland {
    connection: Connection,
    queue: QueueHandle<State>,
    control: Control,
}

impl Wayland {
    /// Make breve the clipboard's owner, offering `bytes` as each of `mimes`.
    pub(super) fn offer(&self, mimes: &[&str], bytes: Vec<u8>) -> bool {
        let mimes = mimes.iter().chain([&OURS]).copied();
        self.control.offer(&self.queue, mimes, bytes);
        self.connection.flush().log_err().is_some()
    }
}

/// Whether this process is the only one keeping history in `dir`: two would each number
/// entries from their own count and overwrite and expire each other's files. Held until exit.
pub fn claim(dir: &Path) -> bool {
    std::fs::create_dir_all(dir).log_err();
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(".lock"));
    let Some(file) = file.log_err() else {
        return false;
    };
    file.try_lock().is_ok() && CLAIM.set(file).is_ok()
}

/// Start watching; `on_copy` runs on the watcher's thread for each copy, `on_hotkey` for each
/// press of the palette's shortcut, where the desktop's portal gives one.
pub fn spawn(
    on_copy: impl Fn(Copy) + Send + Sync + 'static,
    on_hotkey: impl Fn(usize) + Send + Sync + 'static,
) {
    let handlers = Handlers {
        copy: Box::new(on_copy),
    };
    if HANDLERS.set(handlers).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("breve-clipboard-start".into())
        .spawn(|| {
            if wayland().is_none() {
                eprintln!("breve: no clipboard history: the compositor has no data-control");
            }
        });
    spawned.log_err();
    let shortcut = Shortcut {
        id: "clipboard".into(),
        description: "Clipboard history".into(),
        keys: "CTRL+ALT+v".into(),
    };
    shortcuts::bind("clipboard", vec![shortcut], move |id| {
        if id == "clipboard" {
            on_hotkey(0);
        }
    });
}

/// Tell the history of a copy breve made itself, which the watcher doesn't read back.
pub(super) fn report(copy: Copy) {
    if WATCHING.load(Ordering::Relaxed)
        && let Some(handlers) = HANDLERS.get()
    {
        (handlers.copy)(copy);
    }
}

/// The watcher's connection, started on first use. Blocks for a round trip the first time.
pub(super) fn wayland() -> Option<&'static Wayland> {
    WAYLAND
        .get_or_init(|| {
            let (tx, rx) = mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("breve-clipboard".into())
                .spawn(move || match connect() {
                    Some((wayland, queue)) => {
                        let connection = wayland.connection.clone();
                        tx.send(Some(wayland)).log_err();
                        run(&connection, queue);
                    }
                    None => {
                        tx.send(None).log_err();
                    }
                });
            spawned.log_err()?;
            rx.recv().ok().flatten()
        })
        .as_ref()
}

fn connect() -> Option<(Wayland, EventQueue<State>)> {
    let connection = Connection::connect_to_env().ok()?;
    let (globals, queue) = registry_queue_init::<State>(&connection).log_err()?;
    let handle = queue.handle();
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).ok()?;
    let wayland = Wayland {
        connection,
        control: Control::bind(&globals, &seat, &handle)?,
        queue: handle,
    };
    Some((wayland, queue))
}

/// What is on the clipboard now. Asked on a connection of its own, since the watcher's may be off,
/// or be what must answer.
fn current() -> Option<(Wayland, Offer)> {
    let (wayland, mut queue) = connect()?;
    let mut state = State::default();
    queue.roundtrip(&mut state).log_err()?;
    Some((wayland, state.fresh.take()?))
}

/// The files on the clipboard now, if that is what is on it: for Quick convert.
pub(super) fn current_files() -> Option<Vec<PathBuf>> {
    let (wayland, offer) = current()?;
    read_files(&wayland.connection, &offer)
}

/// The text on the clipboard now, private or not: for a snippet that asks for it.
pub fn current_text() -> Option<String> {
    let (wayland, offer) = current()?;
    let mimes = offer.mimes();
    let mime = TEXT
        .into_iter()
        .find(|mime| mimes.iter().any(|m| m == mime))?;
    let text = receive(&wayland.connection, &offer, mime)?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

#[derive(Default)]
struct State {
    /// The clipboard's offer, when it changed since it was last read.
    fresh: Option<Offer>,
}

fn run(connection: &Connection, mut queue: EventQueue<State>) {
    let mut state = State::default();
    loop {
        if queue.blocking_dispatch(&mut state).log_err().is_none() {
            return;
        }
        if let Some(offer) = state.fresh.take()
            && WATCHING.load(Ordering::Relaxed)
            && let Some(handlers) = HANDLERS.get()
            && let Some(copy) = read(connection, &offer)
        {
            (handlers.copy)(copy);
        }
    }
}

fn read(connection: &Connection, offer: &Offer) -> Option<Copy> {
    let mimes = offer.mimes();
    let has = |mime: &str| mimes.iter().any(|m| m == mime);
    if has(OURS) || (has(PASSWORD) && receive(connection, offer, PASSWORD)? == b"secret") {
        return None;
    }
    if let Some(files) = read_files(connection, offer) {
        return copy(Content::Files(files), None);
    }
    if let Some(mime) = TEXT.into_iter().find(|mime| has(mime)) {
        let text = String::from_utf8_lossy(&receive(connection, offer, mime)?).into_owned();
        return copy(Content::Text(text), None);
    }
    let image = mimes
        .iter()
        .find(|m| *m == "image/png")
        .or_else(|| mimes.iter().find(|m| m.starts_with("image/")))?;
    let image = image::load_from_memory(&receive(connection, offer, image)?)
        .log_err()?
        .into_rgba8();
    let (width, height) = image.dimensions();
    let pixels = image.into_raw();
    let content = Content::Image {
        width,
        height,
        hash: fingerprint(&pixels),
    };
    let rgba = dib::Rgba {
        width,
        height,
        pixels,
    };
    copy(content, Some(rgba))
}

fn read_files(connection: &Connection, offer: &Offer) -> Option<Vec<PathBuf>> {
    const LIST: &str = "text/uri-list";
    if !offer.mimes().iter().any(|mime| mime == LIST) {
        return None;
    }
    files(&receive(connection, offer, LIST)?)
}

fn copy(content: Content, pixels: Option<dib::Rgba>) -> Option<Copy> {
    Some(Copy {
        content,
        pixels,
        // Wayland never says which app copied.
        app: None,
    })
}

/// The files a `text/uri-list` names, if all are local.
pub(super) fn files(list: &[u8]) -> Option<Vec<PathBuf>> {
    let list = String::from_utf8_lossy(list);
    let uris = list
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let files = uris.map(file_path).collect::<Option<Vec<_>>>()?;
    (!files.is_empty()).then_some(files)
}

/// Ask the copying app for `mime` and read all it sends.
fn receive(connection: &Connection, offer: &Offer, mime: &str) -> Option<Vec<u8>> {
    let (reader, writer) = std::io::pipe().log_err()?;
    offer.receive(mime, writer.as_fd());
    connection.flush().log_err()?;
    drop(writer);
    read_all(reader)
}

/// Read until the writer closes, giving up on an app that stops sending, or never does.
fn read_all(mut reader: PipeReader) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0; 64 * 1024];
    loop {
        let mut poll = libc::pollfd {
            fd: reader.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid `pollfd` for the length of the call.
        if unsafe { libc::poll(&mut poll, 1, PATIENCE_MS) } <= 0 {
            return None;
        }
        match reader.read(&mut chunk) {
            Ok(0) => return Some(bytes),
            Ok(read) if bytes.len() + read > MAX_COPY => {
                eprintln!("breve: a copy too large for the clipboard history was left out");
                return None;
            }
            Ok(read) => bytes.extend_from_slice(&chunk[..read]),
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: <WlSeat as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uri_list_is_files_only_when_every_line_is_local() {
        let list = b"# copied\r\nfile:///home/me/a%20b.txt\r\nfile:///tmp/c\r\n";
        let expected = vec![PathBuf::from("/home/me/a b.txt"), PathBuf::from("/tmp/c")];
        assert_eq!(files(list), Some(expected));
        assert_eq!(files(b"https://example.com/\r\n"), None);
        assert_eq!(files(b"file:///tmp/c\nhttps://example.com/\n"), None);
        assert_eq!(files(b""), None);
    }
}
