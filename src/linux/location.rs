//! Where the machine is, for the weather kit. GeoClue isn't asked yet.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Off,
    Unavailable,
}

pub fn locate() -> Result<(f64, f64), Error> {
    Err(Error::Off)
}

pub fn us_units() -> bool {
    false
}

pub fn open_settings() -> bool {
    false
}
