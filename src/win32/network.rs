//! This computer's addresses coming and going.

use std::io;

use if_addrs::IfChangeNotifier;

pub struct Changes(IfChangeNotifier);

impl Changes {
    pub fn new() -> io::Result<Changes> {
        IfChangeNotifier::new().map(Changes)
    }

    /// Block until an address may have changed.
    pub fn wait(&mut self) -> io::Result<()> {
        self.0.wait(None).map(drop)
    }
}
