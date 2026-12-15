//! The battery and the power saver, for the HUD. UPower isn't watched yet.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use model::hud::{Power, Saver};

pub enum Reading {
    Power(Power),
    Saver(Saver),
}

pub fn watch(_report: impl Fn(Reading) + Send + Sync + 'static) {}
