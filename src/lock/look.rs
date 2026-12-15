//! What the user chose for the lock screen's look, as it is kept: the background and how it is
//! dimmed and played.

use std::io;

use model::lock_background::{
    Background, DEFAULT_PAUSE, DEFAULT_RATE, Dim, FRAME_RATES, PAUSES, number_of,
};

use crate::autostart::RegString;

const BACKGROUND: RegString<'static> = RegString::new(r"Software\breve", "LockBackground");
/// The last picture and the last video chosen, so a change of kind doesn't ask for them again.
const PICTURE: RegString<'static> = RegString::new(r"Software\breve", "LockPicture");
const VIDEO: RegString<'static> = RegString::new(r"Software\breve", "LockVideo");
const DIM: RegString<'static> = RegString::new(r"Software\breve", "LockDim");
const RATE: RegString<'static> = RegString::new(r"Software\breve", "LockFrameRate");
const PAUSE: RegString<'static> = RegString::new(r"Software\breve", "LockVideoPause");

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) background: Background,
    pub(crate) picture: Option<String>,
    pub(crate) video: Option<String>,
    pub(crate) dim: Dim,
    /// A video's frames a second.
    pub(crate) rate: u32,
    /// Minutes without a touch before a video holds still; 0 for never.
    pub(crate) pause: u32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            background: Background::Cover,
            picture: None,
            video: None,
            dim: Dim::Auto,
            rate: DEFAULT_RATE,
            pause: DEFAULT_PAUSE,
        }
    }
}

impl Look {
    /// How dark the veil over the background is (0 to 255).
    pub(crate) fn veil(&self) -> u8 {
        self.dim.veil(&self.background)
    }
}

pub(crate) fn saved() -> Look {
    let background = BACKGROUND
        .value()
        .map_or(Background::Cover, |spec| Background::parse(&spec));
    let remembered = |own: &RegString, from_background: Option<&str>| {
        own.value()
            .filter(|path| !path.is_empty())
            .or_else(|| from_background.map(str::to_owned))
    };
    let (picture, video) = match &background {
        Background::Gradient(path) | Background::Photo(path) => (Some(path.as_str()), None),
        Background::Video(path) => (None, Some(path.as_str())),
        Background::Cover => (None, None),
    };
    Look {
        picture: remembered(&PICTURE, picture),
        video: remembered(&VIDEO, video),
        background,
        dim: Dim::parse(DIM.value().as_deref().unwrap_or("")),
        rate: number_of(RATE.value().as_deref(), &FRAME_RATES, DEFAULT_RATE),
        pause: number_of(PAUSE.value().as_deref(), &PAUSES, DEFAULT_PAUSE),
    }
}

/// Saves the background, and remembers its file as the last of its kind.
pub(crate) fn set_background(background: &Background) -> io::Result<()> {
    match background {
        Background::Gradient(path) | Background::Photo(path) => PICTURE.set(path)?,
        Background::Video(path) => VIDEO.set(path)?,
        Background::Cover => {}
    }
    BACKGROUND.set(&background.spec())
}

pub(crate) fn set_dim(dim: Dim) -> io::Result<()> {
    DIM.set(dim.id())
}

pub(crate) fn set_rate(rate: u32) -> io::Result<()> {
    RATE.set(&rate.to_string())
}

pub(crate) fn set_pause(minutes: u32) -> io::Result<()> {
    PAUSE.set(&minutes.to_string())
}
