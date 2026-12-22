//! As much HTTP as LocalSend's requests and answers need, each on a connection of its own.

use std::io::{self, BufRead, Read, Take};
use std::net::Ipv4Addr;

use super::PORT;

/// The most of an answer that is read; the real ones are a few hundred bytes, plus a token a file.
const MAX_ANSWER: u64 = 16 * 1024 * 1024;
/// The most of what comes before a body.
const MAX_HEAD: u64 = 64 * 1024;

/// `text` as a query's value.
pub(super) fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                escaped.push(char::from(byte));
            }
            _ => escaped.push_str(&format!("%{byte:02X}")),
        }
    }
    escaped
}

/// What [`escaped`] was given.
fn unescaped(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        rest = after;
        let digits = after.get(..2).and_then(|two| std::str::from_utf8(two).ok());
        match digits.and_then(|two| u8::from_str_radix(two, 16).ok()) {
            Some(byte) if *first == b'%' => {
                bytes.push(byte);
                rest = &after[2..];
            }
            Some(_) | None if *first == b'+' => bytes.push(b' '),
            Some(_) | None => bytes.push(*first),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The head of an HTTP request to `host` with a body of `length` bytes, on a connection of its own.
pub fn request(method: &str, host: Ipv4Addr, path: &str, kind: &str, length: u64) -> String {
    format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}:{PORT}\r\nConnection: close\r\n\
         Content-Type: {kind}\r\nContent-Length: {length}\r\n\r\n"
    )
}

/// The head of the answer to a request, with a JSON body of `length` bytes.
pub fn response(status: u16, length: usize) -> String {
    let word = if status < 300 { "OK" } else { "No" };
    // An answer with no content may not name a length.
    let body = match status {
        204 => String::new(),
        _ => format!("Content-Type: application/json\r\nContent-Length: {length}\r\n"),
    };
    format!("HTTP/1.1 {status} {word}\r\n{body}Connection: close\r\n\r\n")
}

#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Read a whole HTTP answer.
pub fn reply(from: &mut impl BufRead) -> io::Result<Reply> {
    let mut from = from.take(MAX_ANSWER);
    let line = line(&mut from)?;
    let status = (line.split(' ').nth(1))
        .filter(|_| line.starts_with("HTTP/"))
        .and_then(|status| status.parse().ok())
        .ok_or_else(odd)?;
    let length = length(&mut from)?;
    let mut body = Vec::new();
    match length {
        Some(length) => Body::new(from, length).read_to_end(&mut body)?,
        None if status == 204 => 0,
        None => from.read_to_end(&mut body)?,
    };
    Ok(Reply { status, body })
}

/// A request, up to its body.
#[derive(Debug, PartialEq, Eq)]
pub struct Head {
    pub method: String,
    pub path: String,
    query: Vec<(String, String)>,
    length: Length,
}

impl Head {
    pub fn read(from: &mut impl BufRead) -> io::Result<Head> {
        let mut from = from.take(MAX_HEAD);
        let line = line(&mut from)?;
        let mut words = line.split(' ');
        let (Some(method), Some(target), Some(version)) =
            (words.next(), words.next(), words.next())
        else {
            return Err(odd());
        };
        if !version.starts_with("HTTP/1.") {
            return Err(odd());
        }
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        Ok(Head {
            method: method.into(),
            path: path.into(),
            query: (query.split('&'))
                .filter_map(|pair| pair.split_once('='))
                .map(|(name, value)| (unescaped(name), unescaped(value)))
                .collect(),
            length: length(&mut from)?.unwrap_or(Length::Told(0)),
        })
    }

    pub fn asked(&self, name: &str) -> Option<&str> {
        (self.query.iter())
            .find(|(asked, _)| asked == name)
            .map(|(_, value)| value.as_str())
    }

    /// The request's body, to be read from where the head was.
    pub fn body<R: BufRead>(&self, from: R) -> Body<R> {
        Body::new(from, self.length)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Length {
    Told(u64),
    /// Each piece says how long it is.
    Chunked,
}

/// Read the headers, for how long the body after them is, if they say.
fn length(from: &mut impl BufRead) -> io::Result<Option<Length>> {
    let mut length = None;
    loop {
        let line = line(from)?;
        if line.is_empty() {
            return Ok(length);
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("transfer-encoding") {
            if value.eq_ignore_ascii_case("chunked") {
                length = Some(Length::Chunked);
            }
        } else if name.eq_ignore_ascii_case("content-length") && length != Some(Length::Chunked) {
            length = Some(Length::Told(value.parse().map_err(|_| odd())?));
        }
    }
}

/// A body, which ends where it said it would or fails.
pub struct Body<R> {
    from: Take<R>,
    chunked: bool,
    /// A chunk was read, whose end of line is still there.
    within: bool,
    over: bool,
}

impl<R: BufRead> Body<R> {
    fn new(from: R, length: Length) -> Body<R> {
        let (left, chunked) = match length {
            Length::Told(length) => (length, false),
            Length::Chunked => (0, true),
        };
        Body {
            from: from.take(left),
            chunked,
            within: false,
            over: false,
        }
    }

    fn next_chunk(&mut self) -> io::Result<()> {
        let from = self.from.get_mut();
        if self.within {
            line(&mut Read::by_ref(from).take(MAX_HEAD))?;
        }
        let head = line(&mut Read::by_ref(from).take(MAX_HEAD))?;
        let size = head.split(';').next().unwrap_or_default().trim();
        let size = u64::from_str_radix(size, 16).map_err(|_| odd())?;
        if size == 0 {
            self.over = true;
            while !line(&mut Read::by_ref(from).take(MAX_HEAD))?.is_empty() {}
        }
        self.from.set_limit(size);
        self.within = true;
        Ok(())
    }
}

impl<R: BufRead> Read for Body<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if into.is_empty() {
            return Ok(0);
        }
        if self.from.limit() == 0 && self.chunked && !self.over {
            self.next_chunk()?;
        }
        if self.from.limit() == 0 {
            return Ok(0);
        }
        match self.from.read(into)? {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            read => Ok(read),
        }
    }
}

fn odd() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "not HTTP as LocalSend speaks it",
    )
}

/// One line, without its end.
fn line(from: &mut impl BufRead) -> io::Result<String> {
    let mut line = String::new();
    from.read_line(&mut line)?;
    if !line.ends_with('\n') {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read_however_their_length_is_told() {
        let read = |text: &str| reply(&mut text.as_bytes());
        let sized = read("HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nhi and more").unwrap();
        assert_eq!((sized.status, sized.body.as_slice()), (200, &b"hi"[..]));
        let chunked = "HTTP/1.1 403 No\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x\r\nde\r\n0\r\n\r\n";
        assert_eq!(read(chunked).unwrap().body, b"abcde");
        assert_eq!(read("HTTP/1.1 200 OK\r\n\r\nall").unwrap().body, b"all");
        assert_eq!(read("HTTP/1.1 204 No Content\r\n\r\n").unwrap().body, b"");
        assert!(read("HTTP/1.1 200 OK\r\ncontent-length: 9\r\n\r\nhi").is_err());
        assert!(read("SSH-2.0 200\r\n\r\n").is_err());
        assert!(read("").is_err());
    }

    #[test]
    fn a_request_is_read_up_to_its_body() {
        let sent =
            "POST /up?fileId=a%20b&token=u%26v HTTP/1.1\r\nHost: x\r\nContent-Length: 2\r\n\r\nhi!";
        let mut from = sent.as_bytes();
        let head = Head::read(&mut from).unwrap();
        assert_eq!((head.method.as_str(), head.path.as_str()), ("POST", "/up"));
        assert_eq!(head.asked("fileId"), Some("a b"));
        assert_eq!(head.asked("token"), Some("u&v"));
        assert_eq!(head.asked("pin"), None);
        let mut body = String::new();
        head.body(&mut from).read_to_string(&mut body).unwrap();
        assert_eq!(body, "hi");

        let bare = Head::read(&mut "GET /info HTTP/1.1\r\n\r\n".as_bytes()).unwrap();
        assert_eq!(bare.body(&b"more"[..]).read(&mut [0; 4]).unwrap(), 0);
        assert!(Head::read(&mut "GET /info\r\n\r\n".as_bytes()).is_err());
        let endless = "x".repeat(MAX_HEAD as usize + 1);
        assert!(Head::read(&mut endless.as_bytes()).is_err());
    }

    #[test]
    fn a_body_cut_short_is_an_error() {
        let read = |head: &str, body: &str| {
            let head = format!("POST / HTTP/1.1\r\n{head}\r\n\r\n");
            let head = Head::read(&mut head.as_bytes()).unwrap();
            head.body(body.as_bytes()).read_to_end(&mut Vec::new())
        };
        let chunked = "Transfer-Encoding: chunked";
        assert_eq!(read(chunked, "3\r\nabc\r\n0\r\n\r\n").unwrap(), 3);
        assert!(read(chunked, "3\r\nabc\r\n").is_err());
        assert!(read(chunked, "3\r\nab").is_err());
        assert!(read("Content-Length: 3", "ab").is_err());
    }

    #[test]
    fn escaping_goes_both_ways() {
        let name = "a b&c=100%/é+";
        assert_eq!(unescaped(&escaped(name)), name);
        assert_eq!(unescaped("50%"), "50%");
    }
}
