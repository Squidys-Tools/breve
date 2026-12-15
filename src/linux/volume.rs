//! The output volume, for the HUD. Not watched on Linux yet.

pub fn start(_report: impl Fn(f32, bool) + Send + 'static) {}
