//! Keeping the machine awake, for the stay-awake kit. logind's inhibitor isn't taken yet.

use std::io;

pub struct KeepAwake;

impl KeepAwake {
    pub fn new(_display: bool) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "staying awake isn't on Linux yet",
        ))
    }
}
