//! https GETs through the system's `curl`, as Windows uses WinHTTP: no TLS stack of our own to
//! ship. Redirects aren't followed, so callers can vet them. They block, so call them from a
//! worker thread.

use std::io::{self, BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};

use crate::log::LogErr;

/// Seconds to connect, and for a whole small request.
const CONNECT_SECONDS: &str = "5";
const GET_SECONDS: &str = "15";
/// A large download gives up after this many seconds without a byte.
const STALL_SECONDS: &str = "30";

pub enum Response {
    Body(Vec<u8>),
    /// A 3xx, with its `Location`.
    Redirect(String),
    /// The site answered, with nothing for us.
    Missing,
    /// It couldn't be reached, or was busy.
    Failed,
}

/// GET `https://{host}{path}`, keeping at most the first `limit` bytes of the body.
pub fn get(host: &str, path: &str, limit: usize) -> Response {
    let Some(mut child) = curl(host, path, &["--max-time", GET_SECONDS]).log_err() else {
        return Response::Failed;
    };
    let answer = child.stdout.take().and_then(|stdout| {
        let mut reader = BufReader::new(stdout);
        let head = read_head(&mut reader)?;
        let mut body = Vec::new();
        let read = (&mut reader)
            .take(limit as u64)
            .read_to_end(&mut body)
            .is_ok();
        Some((head, body, read))
    });
    // A body cut at `limit` leaves curl writing; it is done with.
    child.kill().log_err();
    child.wait().log_err();
    match answer {
        Some((head, _, _)) if (300..400).contains(&head.status) => match head.location {
            Some(location) => Response::Redirect(location),
            None => Response::Failed,
        },
        Some((head, body, true)) if (200..300).contains(&head.status) => Response::Body(body),
        Some((head, _, _)) if (400..500).contains(&head.status) && head.status != 429 => {
            Response::Missing
        }
        Some(_) | None => Response::Failed,
    }
}

/// The answer to a streamed GET, before its body.
pub struct Head {
    pub status: u32,
    /// `Content-Range`, on a 206.
    pub range: Option<String>,
}

pub enum Streamed {
    /// A 3xx, with its `Location`, unfollowed.
    Redirect(String),
    /// Anything else: `head` saw it and `body` had all of the body it accepted.
    Done,
}

/// GET `https://{host}{path}` from byte `from` on (a `Range` request when it isn't 0), for files
/// too large to hold. `head` sees the status first and may refuse the body with an error; `body`
/// then takes it a piece at a time, and its error stops the transfer. A broken connection is an
/// error too, so the caller can resume from what it kept.
pub fn stream(
    host: &str,
    path: &str,
    from: u64,
    head: &mut dyn FnMut(&Head) -> io::Result<()>,
    body: &mut dyn FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<Streamed> {
    let range = format!("Range: bytes={from}-");
    let mut extra = vec!["--speed-limit", "1", "--speed-time", STALL_SECONDS];
    if from > 0 {
        extra.extend(["--header", &range]);
    }
    let mut child = curl(host, path, &extra).map_err(|_| {
        io::Error::new(
            io::ErrorKind::NotConnected,
            "Couldn't reach the download server (is curl installed?)",
        )
    })?;
    let result = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::from(io::ErrorKind::BrokenPipe))
        .and_then(|stdout| transfer(stdout, head, body));
    let status = match &result {
        Ok(_) => child.wait()?,
        Err(_) => {
            child.kill().log_err();
            child.wait()?
        }
    };
    match result? {
        Streamed::Done if !status.success() => Err(io::Error::new(
            io::ErrorKind::ConnectionAborted,
            "The download was interrupted",
        )),
        streamed @ (Streamed::Done | Streamed::Redirect(_)) => Ok(streamed),
    }
}

fn transfer(
    stdout: impl Read,
    head: &mut dyn FnMut(&Head) -> io::Result<()>,
    body: &mut dyn FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<Streamed> {
    let mut reader = BufReader::with_capacity(256 * 1024, stdout);
    let answer = read_head(&mut reader).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotConnected,
            "Couldn't reach the download server",
        )
    })?;
    if (300..400).contains(&answer.status) {
        return answer
            .location
            .map(Streamed::Redirect)
            .ok_or_else(|| io::Error::other("a redirect with nowhere to go"));
    }
    head(&Head {
        status: answer.status,
        range: answer.range,
    })?;
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok(Streamed::Done);
        }
        let taken = chunk.len();
        body(chunk)?;
        reader.consume(taken);
    }
}

/// `curl` writing the response's headers, then its body, to stdout: https only, no redirects.
fn curl(host: &str, path: &str, extra: &[&str]) -> io::Result<Child> {
    Command::new("curl")
        .args([
            "--silent",
            "--include",
            "--suppress-connect-headers",
            "--proto",
            "=https",
            "--connect-timeout",
            CONNECT_SECONDS,
        ])
        .args(extra)
        .arg(format!("https://{host}{path}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

#[derive(Debug, PartialEq, Eq)]
struct Answer {
    status: u32,
    location: Option<String>,
    range: Option<String>,
}

/// The status line and headers, up to the blank line before the body.
fn read_head(reader: &mut impl BufRead) -> Option<Answer> {
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let status = line.split_whitespace().nth(1)?.parse().ok()?;
    let mut answer = Answer {
        status,
        location: None,
        range: None,
    };
    loop {
        line.clear();
        if reader.read_line(&mut line).ok()? == 0 {
            return Some(answer);
        }
        let header = line.trim_end();
        if header.is_empty() {
            return Some(answer);
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        let value = Some(value.trim().to_owned());
        if name.eq_ignore_ascii_case("location") {
            answer.location = value;
        } else if name.eq_ignore_ascii_case("content-range") {
            answer.range = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curls_headers_are_read_up_to_the_body() {
        let text = "HTTP/2 302 \r\nlocation: https://cdn.example/a\r\nserver: x\r\n\r\nbody";
        let mut reader = BufReader::new(text.as_bytes());
        let answer = read_head(&mut reader).unwrap();
        assert_eq!(answer.status, 302);
        assert_eq!(answer.location.as_deref(), Some("https://cdn.example/a"));
        let mut rest = String::new();
        reader.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "body");
        let partial = "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-9/10\r\n\r\n";
        let answer = read_head(&mut BufReader::new(partial.as_bytes())).unwrap();
        assert_eq!(
            (answer.status, answer.range.as_deref()),
            (206, Some("bytes 5-9/10"))
        );
        assert!(read_head(&mut BufReader::new(&b"garbage"[..])).is_none());
    }
}
