//! What an https GET answers, the same through WinHTTP and through `curl`.

pub enum Response {
    Body(Vec<u8>),
    /// A 3xx, with its `Location`; redirects aren't followed, so the caller can vet them.
    Redirect(String),
    /// The site answered, with nothing for us.
    Missing,
    /// It couldn't be reached, or was busy.
    Failed,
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
