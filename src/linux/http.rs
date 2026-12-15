//! https GETs. No client on Linux yet: every request fails as an unreachable site would.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use std::io;

pub enum Response {
    Body(Vec<u8>),
    Redirect(String),
    Missing,
    Failed,
}

pub fn get(_host: &str, _path: &str, _limit: usize) -> Response {
    Response::Failed
}

pub struct Head {
    pub status: u32,
    pub range: Option<String>,
}

pub enum Streamed {
    Redirect(String),
    Done,
}

pub fn stream(
    _host: &str,
    _path: &str,
    _from: u64,
    _head: &mut dyn FnMut(&Head) -> io::Result<()>,
    _body: &mut dyn FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<Streamed> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "downloads aren't on Linux yet",
    ))
}
