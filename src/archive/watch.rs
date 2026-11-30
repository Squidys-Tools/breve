//! What a running zip or extraction counts its bytes into, and what stops it once cancelled.

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use model::archive::Progress;

pub(crate) struct Watch<'a> {
    cancel: &'a AtomicBool,
    started: Instant,
    progress: Progress,
    tell: &'a mut dyn FnMut(u8),
}

impl<'a> Watch<'a> {
    /// A job starting now, stopped once `cancel` is set, that hands `tell` its percent.
    pub(crate) fn new(cancel: &'a AtomicBool, tell: &'a mut dyn FnMut(u8)) -> Self {
        let started = Instant::now();
        Self {
            cancel,
            started,
            progress: Progress::new(0, started),
            tell,
        }
    }

    /// Measured: `total` bytes to go through.
    pub(super) fn start(&mut self, total: u64) {
        self.progress = Progress::new(total, self.started);
    }

    /// `bytes` more went through. A cancelled job stops here.
    pub(super) fn count(&mut self, bytes: u64) -> io::Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
        }
        if let Some(percent) = self.progress.advance(bytes, Instant::now()) {
            (self.tell)(percent);
        }
        Ok(())
    }
}

/// `io::copy`, counted into `watch` between reads. A counting reader inside `io::copy` couldn't
/// stop it: `io::copy` retries a read that fails `Interrupted`, which is how a job stops.
pub(super) fn copy(
    reader: &mut impl Read,
    writer: &mut impl Write,
    watch: &mut Watch,
) -> io::Result<()> {
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        };
        writer.write_all(&buffer[..read])?;
        watch.count(read as u64)?;
    }
}
