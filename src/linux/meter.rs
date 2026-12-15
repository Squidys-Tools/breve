//! The output's peak level, for the player's bars. Not read on Linux yet.

pub struct Meter;

impl Meter {
    pub fn open() -> Self {
        Meter
    }

    pub fn peak(&self) -> f32 {
        0.0
    }
}
