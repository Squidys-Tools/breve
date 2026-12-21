//! The output's peak level, for the player's bars: `parec` records the default output's monitor,
//! downmixed to 8 kHz mono, and a thread keeps the loudest sample of each short read. One
//! recording serves every meter open at once and stops with the last of them, so it runs only
//! while the bars move.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::log::{LogErr, log};

/// 15 ms at 8 kHz, 16-bit mono.
const CHUNK: usize = 240;

/// No recording (no `parec`, no sound server) reads as silence.
pub struct Meter(Option<Arc<Recording>>);

struct Recording {
    child: Mutex<Child>,
    /// The latest read's peak, 0 to 1, as `f32` bits.
    peak: Arc<AtomicU32>,
}

static SHARED: Mutex<Weak<Recording>> = Mutex::new(Weak::new());

impl Meter {
    pub fn open() -> Self {
        let Ok(mut shared) = SHARED.lock() else {
            return Meter(None);
        };
        if let Some(recording) = shared.upgrade() {
            return Meter(Some(recording));
        }
        let recording = record().map(Arc::new);
        if let Some(recording) = &recording {
            *shared = Arc::downgrade(recording);
        }
        Meter(recording)
    }

    /// How loud the latest audio is, 0 to 1.
    pub fn peak(&self) -> f32 {
        self.0.as_ref().map_or(0.0, |recording| {
            f32::from_bits(recording.peak.load(Ordering::Relaxed))
        })
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            child.kill().log_err();
            child.wait().log_err();
        }
    }
}

fn record() -> Option<Recording> {
    let spawned = Command::new("parec")
        .args([
            "--device=@DEFAULT_MONITOR@",
            "--raw",
            "--format=s16le",
            "--rate=8000",
            "--channels=1",
            "--latency-msec=15",
            "--client-name=breve",
            "--stream-name=Level bars",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(why) => {
            log(&format!("no level bars: parec didn't start ({why})"));
            return None;
        }
    };
    let mut output = child.stdout.take()?;
    let peak = Arc::new(AtomicU32::new(0));
    let latest = peak.clone();
    let spawned = std::thread::Builder::new()
        .name("breve-meter".into())
        .spawn(move || {
            let mut buffer = [0u8; CHUNK];
            // Whole chunks: a pipe's short read can hold a few samples near a zero crossing.
            while output.read_exact(&mut buffer).is_ok() {
                latest.store(loudest(&buffer).to_bits(), Ordering::Relaxed);
            }
            latest.store(0, Ordering::Relaxed);
        });
    spawned.log_err();
    Some(Recording {
        child: Mutex::new(child),
        peak,
    })
}

/// The loudest of little-endian 16-bit samples, 0 to 1.
fn loudest(bytes: &[u8]) -> f32 {
    let samples = bytes.as_chunks::<2>().0;
    let top = samples
        .iter()
        .map(|&sample| i16::from_le_bytes(sample).unsigned_abs())
        .max()
        .unwrap_or(0);
    f32::from(top) / 32768.0
}

#[cfg(test)]
mod tests {
    use super::loudest;

    #[test]
    fn the_loudest_sample_either_side_of_zero_is_the_peak() {
        let bytes: Vec<u8> = [100i16, -16384, 8192]
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        assert_eq!(loudest(&bytes), 0.5);
        assert_eq!(loudest(&i16::MIN.to_le_bytes()), 1.0);
        assert_eq!(loudest(&[]), 0.0);
    }
}
