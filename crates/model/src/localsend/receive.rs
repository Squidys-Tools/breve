//! LocalSend's receiving half: who may ask, what is taken once the person at the computer says so,
//! and where it may go. A sender is a stranger on the network, so nothing it says is trusted: a file
//! comes in only with its token, from the address that asked, once, and under a name made safe.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use super::{Device, Info, PORT};
use crate::archive::numbered;

/// Where devices call out to each other.
pub const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 167);
pub const REGISTER: &str = "/api/localsend/v2/register";
pub const PREPARE: &str = "/api/localsend/v2/prepare-upload";
pub const UPLOAD: &str = "/api/localsend/v2/upload";
/// The most of a request with no file in it.
pub const MAX_REQUEST: u64 = 16 * 1024 * 1024;
/// A sender that is silent for this long between two files is gone.
const SILENT: Duration = Duration::from_secs(60);
/// The longest name on the file systems there are, in bytes, with room for a ` (2)`.
const MAX_NAME: usize = 240;
/// The most of a sender's name that is shown.
const MAX_ALIAS: usize = 60;

#[derive(Deserialize)]
struct Announcement {
    #[serde(default)]
    fingerprint: String,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    protocol: Option<String>,
    #[serde(default)]
    announce: Option<bool>,
}

/// The fingerprint of a device that asks everyone, by a multicast, to make themselves known.
/// Breve reaches those with encryption on, on the usual port; `None` for others and for `own`.
pub fn caller(datagram: &[u8], own: &str) -> Option<String> {
    let said: Announcement = serde_json::from_slice(datagram).ok()?;
    let reachable = said.port.is_none_or(|port| port == PORT)
        && said.protocol.is_none_or(|protocol| protocol == "https")
        && said.announce != Some(false);
    (reachable && !said.fingerprint.is_empty() && said.fingerprint != own)
        .then_some(said.fingerprint)
}

#[derive(Deserialize)]
struct Asked {
    info: Sender,
    files: BTreeMap<String, File>,
}

#[derive(Deserialize)]
struct Sender {
    #[serde(flatten)]
    device: Info,
    #[serde(default)]
    fingerprint: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    file_name: String,
    size: u64,
}

/// What a device asks to send.
#[derive(Debug, PartialEq, Eq)]
pub struct Offer {
    pub from: Device,
    /// What it says its certificate's is.
    pub fingerprint: String,
    pub files: Vec<Offered>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Offered {
    id: String,
    /// The folders it goes in, then its own name.
    parts: Vec<String>,
    size: u64,
}

impl Offer {
    pub fn read(body: &[u8]) -> Option<Offer> {
        let asked: Asked = serde_json::from_slice(body).ok()?;
        let mut from: Device = asked.info.device.into();
        from.name = (from.name.chars())
            .filter(|&c| !misleads(c))
            .take(MAX_ALIAS)
            .collect();
        let files = (asked.files.into_iter()).map(|(id, file)| Offered {
            id,
            parts: parts(&file.file_name),
            size: file.size,
        });
        Some(Offer {
            from,
            fingerprint: asked.info.fingerprint,
            files: files.collect(),
        })
    }

    pub fn size(&self) -> u64 {
        (self.files.iter()).fold(0, |sum, file| sum.saturating_add(file.size))
    }

    /// The file's name, or how many there are.
    pub fn what(&self) -> String {
        match self.files.as_slice() {
            [one] => one.parts.last().cloned().unwrap_or_default(),
            many => format!("{} files", many.len()),
        }
    }
}

/// A control character, or one that turns the direction of the text, to pass `exe.jpg` off.
fn misleads(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// `name`, which may have folders, in parts that are each a plain name on Windows and Linux. Never
/// none, and none that leads out of the folder it goes in.
fn parts(name: &str) -> Vec<String> {
    let parts: Vec<String> = (name.split(['/', '\\']))
        .filter(|part| !part.trim_matches([' ', '.']).is_empty())
        .map(plain)
        .collect();
    if parts.is_empty() {
        return vec!["file".into()];
    }
    parts
}

fn plain(part: &str) -> String {
    let mut name: String = (part.nfc())
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if misleads(c) => '_',
            c => c,
        })
        .collect();
    if name.len() > MAX_NAME {
        // The extension says what opens it.
        let dot = (name.rfind('.')).filter(|&dot| dot > 0 && name.len() - dot <= 16);
        let end = name.split_off(dot.unwrap_or(name.len()));
        name.truncate(name.floor_char_boundary(MAX_NAME - end.len()));
        name.push_str(&end);
    }
    // Windows drops these, so two names would be one.
    name.truncate(name.trim_end_matches([' ', '.']).len());
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
    let numbered = (stem.char_indices().nth(3)).is_some_and(|(at, digit)| {
        let (port, digits) = stem.split_at(at);
        ["COM", "LPT"].iter().any(|p| port.eq_ignore_ascii_case(p))
            && digits.len() == digit.len_utf8()
            && matches!(digit, '0'..='9' | '¹' | '²' | '³')
    });
    if numbered || device.iter().any(|name| stem.eq_ignore_ascii_case(name)) {
        name.insert(0, '_');
    }
    name
}

/// Where a file (or, with `folder`, a folder) called `name` may go in `dir`, best first.
pub fn places(dir: &Path, name: &str, folder: bool) -> impl Iterator<Item = PathBuf> {
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 && !folder => name.split_at(dot),
        Some(_) | None => (name, ""),
    };
    numbered(dir, OsStr::new(stem), extension)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Waiting,
    Coming,
    Came,
    Failed,
}

struct Expected {
    id: String,
    token: String,
    parts: Vec<String>,
    size: u64,
    state: State,
}

/// An offer that was accepted, until its files are in.
pub struct Session {
    id: String,
    from: Ipv4Addr,
    files: Vec<Expected>,
    /// When a file last started or ended.
    heard: Instant,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Accepted<'a> {
    session_id: &'a str,
    files: BTreeMap<&'a str, &'a str>,
}

/// A file about to come in.
#[derive(Debug, PartialEq, Eq)]
pub struct Coming {
    pub at: usize,
    pub parts: Vec<String>,
    pub size: u64,
}

impl Session {
    /// `secret` makes the session's id and a token a file, none of which can be guessed.
    pub fn new(
        from: Ipv4Addr,
        offer: Offer,
        now: Instant,
        mut secret: impl FnMut() -> io::Result<String>,
    ) -> io::Result<Session> {
        let files = (offer.files.into_iter()).map(|file| {
            Ok(Expected {
                id: file.id,
                token: secret()?,
                parts: file.parts,
                size: file.size,
                state: State::Waiting,
            })
        });
        let files = files.collect::<io::Result<_>>()?;
        Ok(Session {
            id: secret()?,
            from,
            files,
            heard: now,
        })
    }

    /// Tells the sender what it needs to send each file.
    pub fn accepted(&self) -> io::Result<Vec<u8>> {
        Ok(serde_json::to_vec(&Accepted {
            session_id: &self.id,
            files: (self.files.iter())
                .map(|file| (file.id.as_str(), file.token.as_str()))
                .collect(),
        })?)
    }

    pub fn is(&self, from: Ipv4Addr, id: Option<&str>) -> bool {
        self.from == from && id == Some(self.id.as_str())
    }

    /// The file `id`, if `token` lets it in and it isn't in or coming already.
    pub fn begin(&mut self, id: &str, token: &str, now: Instant) -> Option<Coming> {
        let at = (self.files.iter()).position(|file| file.id == id && file.token == token)?;
        let file = self.files.get_mut(at)?;
        if file.state != State::Waiting {
            return None;
        }
        file.state = State::Coming;
        self.heard = now;
        Some(Coming {
            at,
            parts: file.parts.clone(),
            size: file.size,
        })
    }

    pub fn end(&mut self, at: usize, came: bool, now: Instant) {
        if let Some(file) = self.files.get_mut(at) {
            file.state = if came { State::Came } else { State::Failed };
            self.heard = now;
        }
    }

    /// A file is on its way in.
    pub fn busy(&self) -> bool {
        self.files.iter().any(|file| file.state == State::Coming)
    }

    /// Nothing more is to come: every file is in or failed, or the sender has gone silent.
    pub fn over(&self, now: Instant) -> bool {
        let waiting = (self.files.iter()).any(|file| file.state == State::Waiting);
        let silent = now.saturating_duration_since(self.heard) >= SILENT;
        !self.busy() && (silent || !waiting)
    }

    /// How many came, out of how many.
    pub fn tally(&self) -> (usize, usize) {
        let came = (self.files.iter()).filter(|file| file.state == State::Came);
        (came.count(), self.files.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 7);

    fn offer() -> Offer {
        let asked = br#"{"info":{"alias":"Nice\n Orange","deviceType":"mobile","fingerprint":"AB",
            "version":"2.1"},"files":{
            "a":{"id":"a","fileName":"trip/one.jpg","size":3,"fileType":"image/jpeg"},
            "b":{"id":"b","fileName":"two.jpg","size":4,"fileType":"image/jpeg"}}}"#;
        Offer::read(asked).unwrap()
    }

    fn session(now: Instant) -> Session {
        let mut count = 0;
        Session::new(PHONE, offer(), now, || {
            count += 1;
            Ok(format!("secret{count}"))
        })
        .unwrap()
    }

    #[test]
    fn an_offer_says_who_and_what() {
        let mut offer = offer();
        assert_eq!(offer.from.name, "Nice Orange");
        assert_eq!(offer.fingerprint, "AB");
        assert_eq!((offer.what(), offer.size()), ("2 files".into(), 7));
        offer.files.pop();
        assert_eq!(offer.what(), "one.jpg");
        assert_eq!(Offer::read(b"{}"), None);
    }

    #[test]
    fn only_callers_that_can_be_answered_are() {
        let call = |more: &str| {
            let said = format!(r#"{{"alias":"x","fingerprint":"AB"{more}}}"#);
            caller(said.as_bytes(), "ME").is_some()
        };
        assert!(call(r#","port":53317,"protocol":"https","announce":true"#));
        assert!(call(""));
        assert!(!call(r#","port":4000"#));
        assert!(!call(r#","protocol":"http""#));
        assert!(!call(r#","announce":false"#));
        assert_eq!(caller(br#"{"fingerprint":"ME"}"#, "ME"), None);
        assert_eq!(caller(b"hello", "ME"), None);
    }

    #[test]
    fn a_name_never_leads_out_of_its_folder() {
        assert_eq!(parts("../../etc/passwd"), ["etc", "passwd"]);
        assert_eq!(parts(r"C:\Windows\x.dll"), ["C_", "Windows", "x.dll"]);
        assert_eq!(parts("/a/./b"), ["a", "b"]);
        for nothing in ["", "/", "..", ". .", "../"] {
            assert_eq!(parts(nothing), ["file"]);
        }
    }

    #[test]
    fn a_name_is_one_windows_takes_and_shows_as_it_is() {
        assert_eq!(plain("a<b>:c\"|?*\n"), "a_b__c_____");
        assert_eq!(plain("photo\u{202e}gpj.exe"), "photo_gpj.exe");
        assert_eq!(plain("end. ."), "end");
        assert_eq!(plain("nul.txt"), "_nul.txt");
        assert_eq!(plain("COM1"), "_COM1");
        assert_eq!(plain("com²"), "_com²");
        assert_eq!(plain("comet"), "comet");
        assert_eq!(plain("e\u{301}te\u{301}"), "\u{e9}t\u{e9}");
        assert_eq!(plain(".bashrc"), ".bashrc");
        let long = plain(&format!("{}.jpeg", "é".repeat(200)));
        assert!(long.len() <= MAX_NAME && long.ends_with("é.jpeg"));
    }

    #[test]
    fn a_taken_name_is_numbered_before_its_extension() {
        let second = |name, folder| places(Path::new("d"), name, folder).nth(1).unwrap();
        assert_eq!(second("a.b.jpg", false), Path::new("d").join("a.b (2).jpg"));
        assert_eq!(second(".rc", false), Path::new("d").join(".rc (2)"));
        assert_eq!(second("v1.2", true), Path::new("d").join("v1.2 (2)"));
    }

    #[test]
    fn a_file_comes_in_once_and_only_with_its_token() {
        let now = Instant::now();
        let mut session = session(now);
        let said: serde_json::Value = serde_json::from_slice(&session.accepted().unwrap()).unwrap();
        assert_eq!(said["files"]["a"], "secret1");
        let id = said["sessionId"].as_str();
        assert!(session.is(PHONE, id));
        assert!(!session.is(Ipv4Addr::LOCALHOST, id));
        assert!(!session.is(PHONE, None));

        assert_eq!(session.begin("a", "secret2", now), None);
        let coming = session.begin("a", "secret1", now).unwrap();
        assert_eq!((coming.parts.len(), coming.size), (2, 3));
        assert_eq!(session.begin("a", "secret1", now), None);
        session.end(coming.at, true, now);
        assert_eq!(session.begin("a", "secret1", now), None);
        assert_eq!(session.tally(), (1, 2));
    }

    #[test]
    fn a_session_ends_with_its_files_or_its_sender() {
        let now = Instant::now();
        let mut session = session(now);
        assert!(!session.over(now));
        assert!(session.over(now + SILENT));
        let one = session.begin("a", "secret1", now).unwrap();
        // A long file isn't silence.
        assert!(!session.over(now + 2 * SILENT));
        session.end(one.at, true, now + SILENT);
        assert!(!session.over(now + SILENT));
        let two = session.begin("b", "secret2", now + SILENT).unwrap();
        session.end(two.at, false, now + SILENT);
        assert!(session.over(now + SILENT));
        assert_eq!(session.tally(), (1, 2));
    }
}
