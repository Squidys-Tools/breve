//! What breve says on stderr: the event trace the live checks read, and failures nobody else
//! hears about.

use std::fmt::Debug;
use std::io;
use std::panic::Location;

use ::log::{LevelFilter, Log, Metadata, Record};

use crate::config;

/// Event trace for scripted tests; silent unless BREVE_LOG is set.
pub fn log(message: &str) {
    if config::get().log {
        eprintln!("breve: {message}");
    }
}

/// For a fallible call whose failure changes nothing for the caller: the failure is reported
/// with where it happened, instead of dropped with `let _ =`.
pub trait LogErr<T> {
    fn log_err(self) -> Option<T>;
}

impl<T, E: Debug> LogErr<T> for Result<T, E> {
    #[track_caller]
    fn log_err(self) -> Option<T> {
        match self {
            Ok(value) => Some(value),
            Err(err) => {
                let at = Location::caller();
                eprintln!("breve: {}:{}: {err:?}", at.file(), at.line());
                None
            }
        }
    }
}

/// Prints what the glass (`gpui_glass`) logs as breve's own lines: failures always, the rest in the
/// event trace.
struct Forward;

/// Have the glass's log heard. Once, at startup.
pub fn forward() {
    if ::log::set_logger(&Forward).is_ok() {
        ::log::set_max_level(LevelFilter::Info);
    }
}

impl Log for Forward {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.target().starts_with("gpui_glass")
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        if record.level() == ::log::Level::Error {
            let at = (
                record.file().unwrap_or_default(),
                record.line().unwrap_or(0),
            );
            eprintln!("breve: {}:{}: {}", at.0, at.1, record.args());
        } else {
            log(&record.args().to_string());
        }
    }

    fn flush(&self) {}
}

/// Removing what is already gone is not a failure.
pub trait MissingOk {
    fn missing_ok(self) -> Self;
}

impl MissingOk for io::Result<()> {
    fn missing_ok(self) -> Self {
        match self {
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}
