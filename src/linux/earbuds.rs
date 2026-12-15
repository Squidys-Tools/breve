//! Earbuds' and headsets' batteries, for the glance. BlueZ isn't watched yet.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use model::headset::{Identity, Power};

pub struct Seen {
    pub container: String,
    pub identity: Identity,
    pub power: Option<Power>,
    pub change: Change,
}

pub enum Change {
    Connected,
    Disconnected,
    Battery { was: Option<Power> },
}

pub fn watch(_report: impl Fn(Seen) + Send + 'static) {}
