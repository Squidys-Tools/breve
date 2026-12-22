//! LocalSend's protocol (v2, <https://github.com/localsend/protocol>). Here, the sending half: whom to ask, what
//! to say and what the answers mean; `receive` has the other one and `http` what both are carried
//! by. The connections are the app's.

mod http;
pub mod receive;

use std::collections::BTreeMap;
use std::io;
use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

use http::escaped;
pub use http::{Body, Head, Reply, reply, request, response};

/// Where every LocalSend listens unless told otherwise.
pub const PORT: u16 = 53317;
const VERSION: &str = "2.1";
/// A machine can be on many networks, most of them virtual: the first few are looked at.
const MAX_NETWORKS: usize = 4;

/// Every other address in the /24 around each of `own`, whatever the network's real size: a
/// virtual switch's /20 would take minutes.
pub fn neighbours(own: &[Ipv4Addr]) -> Vec<Ipv4Addr> {
    let mut networks: Vec<[u8; 3]> = Vec::new();
    for [a, b, c, _] in own.iter().map(Ipv4Addr::octets) {
        if !networks.contains(&[a, b, c]) {
            networks.push([a, b, c]);
        }
    }
    networks.truncate(MAX_NETWORKS);
    (1..=254)
        .flat_map(|host| (networks.iter()).map(move |&[a, b, c]| Ipv4Addr::new(a, b, c, host)))
        .filter(|address| !own.contains(address))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mobile,
    Computer,
}

/// What a device says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    /// "iPhone", "Windows": what it is, if it says.
    pub model: Option<String>,
    pub kind: Kind,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    alias: String,
    device_model: Option<String>,
    device_type: Option<String>,
}

pub const INFO: &str = "/api/localsend/v2/info";

/// The device behind an answer to [`INFO`].
pub fn device(body: &[u8]) -> Option<Device> {
    let info: Info = serde_json::from_slice(body).ok()?;
    Some(info.into())
}

impl From<Info> for Device {
    fn from(info: Info) -> Device {
        Device {
            name: info.alias,
            model: info.device_model.filter(|model| !model.is_empty()),
            kind: match info.device_type.as_deref() {
                Some("mobile") => Kind::Mobile,
                Some(_) | None => Kind::Computer,
            },
        }
    }
}

/// A file to send: its name there, with the folders it was sent in, and its size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub name: String,
    pub size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Offer<'a> {
    info: Me<'a>,
    files: BTreeMap<String, FileInfo<'a>>,
}

/// What this computer says of itself.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Me<'a> {
    alias: &'a str,
    version: &'a str,
    device_model: &'a str,
    device_type: &'a str,
    fingerprint: &'a str,
    port: u16,
    protocol: &'a str,
    download: bool,
    /// Asks the others to make themselves known in return.
    announce: bool,
}

impl<'a> Me<'a> {
    /// `name` is this computer's, `system` its kind, and `fingerprint` its certificate's.
    pub fn new(name: &'a str, system: &'a str, fingerprint: &'a str) -> Me<'a> {
        Me {
            alias: name,
            version: VERSION,
            device_model: system,
            device_type: "desktop",
            fingerprint,
            port: PORT,
            protocol: "https",
            download: false,
            announce: false,
        }
    }

    pub fn said(&self) -> io::Result<Vec<u8>> {
        Ok(serde_json::to_vec(self)?)
    }

    /// What is told to everyone at once.
    pub fn announced(self) -> io::Result<Vec<u8>> {
        Me {
            announce: true,
            ..self
        }
        .said()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileInfo<'a> {
    id: String,
    file_name: &'a str,
    size: u64,
    file_type: &'a str,
}

/// The request that asks a device to take `files`, each known by its place in the list.
pub fn offer(me: Me, files: &[Offered]) -> io::Result<Vec<u8>> {
    let offer = Offer {
        info: me,
        files: (files.iter().enumerate())
            .map(|(at, file)| {
                let info = FileInfo {
                    id: at.to_string(),
                    file_name: &file.name,
                    size: file.size,
                    file_type: mime(&file.name),
                };
                (at.to_string(), info)
            })
            .collect(),
    };
    Ok(serde_json::to_vec(&offer)?)
}

/// What the receiver sorts the file by: a phone puts pictures and videos in its gallery.
fn mime(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" => "audio/ogg",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "apk" => "application/vnd.android.package-archive",
        "txt" | "md" | "log" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Where the offer goes; with the PIN, for a device that asks for one.
pub fn offer_path(pin: Option<&str>) -> String {
    let path = "/api/localsend/v2/prepare-upload";
    match pin {
        Some(pin) => format!("{path}?pin={}", escaped(pin)),
        None => path.into(),
    }
}

/// Takes back an offer nobody answered yet; once taken, [`Session::cancel_path`] ends it.
pub const WITHDRAW: &str = "/api/localsend/v2/cancel";

/// What a device said to an offer.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Accepted(Session),
    /// It has all it wants already.
    Nothing,
    /// It wants its PIN, or another than the one it got.
    Pin,
    Refused(&'static str),
}

/// An accepted offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    id: String,
    /// The files it takes, by their place in the offer, with the token that lets each in.
    tokens: BTreeMap<usize, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Accepted {
    session_id: String,
    files: BTreeMap<String, String>,
}

pub fn answer(reply: &Reply) -> Answer {
    match reply.status {
        200 => match serde_json::from_slice::<Accepted>(&reply.body) {
            Ok(accepted) => Answer::Accepted(Session {
                id: accepted.session_id,
                tokens: (accepted.files.into_iter())
                    .filter_map(|(at, token)| Some((at.parse().ok()?, token)))
                    .collect(),
            }),
            Err(_) => Answer::Refused("It answered in a way Breve doesn't understand"),
        },
        204 => Answer::Nothing,
        401 => Answer::Pin,
        403 => Answer::Refused("They said no"),
        409 => Answer::Refused("It's busy with another transfer"),
        429 => Answer::Refused("Too many wrong PINs. Try again later"),
        _ => Answer::Refused("Something went wrong on the other device"),
    }
}

impl Session {
    /// The files to send, by their place in the offer.
    pub fn files(&self) -> impl ExactSizeIterator<Item = usize> {
        self.tokens.keys().copied()
    }

    /// Where file `at` goes.
    pub fn upload_path(&self, at: usize) -> Option<String> {
        Some(format!(
            "/api/localsend/v2/upload?sessionId={}&fileId={at}&token={}",
            escaped(&self.id),
            escaped(self.tokens.get(&at)?)
        ))
    }

    pub fn cancel_path(&self) -> String {
        format!("{WITHDRAW}?sessionId={}", escaped(&self.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_neighbour_is_asked_once_and_never_oneself() {
        let own = [
            Ipv4Addr::new(192, 168, 1, 20),
            Ipv4Addr::new(192, 168, 1, 21),
            Ipv4Addr::new(10, 0, 0, 5),
        ];
        let asked = neighbours(&own);
        assert_eq!(asked.len(), 252 + 253);
        assert!(own.iter().all(|address| !asked.contains(address)));
        assert!(asked.contains(&Ipv4Addr::new(10, 0, 0, 254)));
        let many: Vec<_> = (0..9).map(|n| Ipv4Addr::new(172, 17, n, 1)).collect();
        assert_eq!(neighbours(&many).len(), MAX_NETWORKS * 253);
        assert!(neighbours(&[]).is_empty());
    }

    #[test]
    fn a_device_is_known_by_what_it_says() {
        let phone = br#"{"alias":"Nice Orange","version":"2.0","deviceModel":"Samsung",
            "deviceType":"mobile","fingerprint":"x","download":false}"#;
        let phone = device(phone).unwrap();
        assert_eq!(
            (phone.name.as_str(), phone.kind),
            ("Nice Orange", Kind::Mobile)
        );
        let bare = device(br#"{"alias":"Box","deviceType":"toaster"}"#).unwrap();
        assert_eq!((bare.model, bare.kind), (None, Kind::Computer));
        assert_eq!(device(b"<html>"), None);
    }

    #[test]
    fn an_offer_names_each_file_by_its_place() {
        let files = [
            Offered {
                name: "a.PNG".into(),
                size: 3,
            },
            Offered {
                name: "trip/b".into(),
                size: 4,
            },
        ];
        let offer = offer(Me::new("desk", "Linux", "AB"), &files).unwrap();
        let offer: serde_json::Value = serde_json::from_slice(&offer).unwrap();
        assert_eq!(offer["info"]["alias"], "desk");
        assert_eq!(offer["info"]["deviceType"], "desktop");
        assert_eq!(offer["files"]["0"]["fileType"], "image/png");
        assert_eq!(offer["files"]["1"]["fileName"], "trip/b");
        assert_eq!(offer["files"]["1"]["id"], "1");
    }

    #[test]
    fn an_answer_says_which_files_to_send_and_how() {
        let ok = Reply {
            status: 200,
            body: br#"{"sessionId":"s 1","files":{"10":"t","2":"u&v"}}"#.to_vec(),
        };
        let Answer::Accepted(session) = answer(&ok) else {
            panic!("not accepted");
        };
        assert_eq!(session.files().collect::<Vec<_>>(), [2, 10]);
        assert_eq!(
            session.upload_path(2).unwrap(),
            "/api/localsend/v2/upload?sessionId=s%201&fileId=2&token=u%26v"
        );
        assert_eq!(session.upload_path(3), None);
        let said = |status| {
            answer(&Reply {
                status,
                body: Vec::new(),
            })
        };
        assert_eq!(said(204), Answer::Nothing);
        assert_eq!(said(401), Answer::Pin);
        assert_eq!(said(403), Answer::Refused("They said no"));
        assert!(matches!(said(200), Answer::Refused(_)));
    }
}
