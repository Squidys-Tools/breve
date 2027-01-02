//! The floating player: what is playing, pulled out of the notch to wherever it is put, at one of three sizes.

use std::time::Instant;

use model::pager::{Step, Swipe};
use model::player::Size;

use crate::float::Float;
use crate::player::Press;
use crate::{Ask, Pulse};

pub const COVER: f32 = 288.0;
pub const PAD: f32 = 16.0;
pub const MINI_ART: f32 = 40.0;
pub const ART: f32 = 48.0;
pub const TITLES: f32 = 40.0;
/// Under the art: the line of where the song is and the buttons, with the room between.
const BELOW: f32 = 84.0;
/// Room for the glass to spring into.
const SPARE: f32 = 24.0;
pub const STAGE: (f32, f32) = {
    let (width, height) = dims(Size::Expanded);
    (width + 2.0 * SPARE, height + 2.0 * SPARE)
};

pub const fn dims(size: Size) -> (f32, f32) {
    match size {
        Size::Mini => (288.0, 56.0),
        Size::Player => (320.0, 14.0 + ART + BELOW),
        Size::Expanded => (COVER + 2.0 * PAD, PAD + COVER + 14.0 + TITLES + BELOW),
    }
}

/// Where its art's middle is from its own: what the pointer holds as it is pulled out.
fn grip(size: Size) -> (f32, f32) {
    let (width, height) = dims(size);
    let (x, y) = match size {
        Size::Mini => (8.0 + MINI_ART / 2.0, height / 2.0),
        Size::Player => (PAD + ART / 2.0, 14.0 + ART / 2.0),
        Size::Expanded => (PAD + COVER / 2.0, PAD + COVER / 2.0),
    };
    (x - width / 2.0, y - height / 2.0)
}

#[derive(Clone, Debug)]
pub enum Act {
    Toggle,
    Close,
    Resize(Size),
    /// Pulled out of the notch by its art, the pointer being here from the middle of the screen's top edge.
    PullOut(f32, f32),
    /// What pulled it out has let go.
    LetGo,
    /// Put with its middle here, from the same.
    Put(f32, f32),
    Over(bool),
    Scroll {
        dx: f32,
        dy: f32,
    },
}

pub struct Floating {
    pub float: Float,
    pub size: Size,
    over: bool,
    pulled: bool,
    swipe: Swipe,
}

impl Default for Floating {
    fn default() -> Self {
        Self {
            float: Float::new((0.0, 560.0)),
            size: Size::Player,
            over: false,
            pulled: false,
            swipe: Swipe::default(),
        }
    }
}

impl Floating {
    /// It shows where the song is, which goes on by the second.
    pub(crate) fn shows_time(&self) -> bool {
        self.float.is_open() && self.size != Size::Mini
    }

    /// The pointer has it by what it was pulled out of the notch by, which has to stay until then.
    pub(crate) fn is_pulled(&self) -> bool {
        self.pulled
    }

    /// Its level bars move: only under the pointer, as they cost the most.
    pub(crate) fn is_heard(&self) -> bool {
        self.shows_time() && self.over
    }

    pub(crate) fn act(&mut self, act: Act, now: Instant, asks: &mut Vec<Ask>) {
        match act {
            Act::Toggle if !self.float.is_open() => self.float.open(dims(self.size)),
            Act::Toggle | Act::Close => {
                self.float.close();
                self.over = false;
            }
            Act::Resize(size) => {
                self.size = size;
                self.float.grow(dims(size));
            }
            Act::PullOut(x, y) => {
                let (left, top) = grip(self.size);
                self.float.at = (x - left, y - top);
                self.float.appear(dims(self.size));
                self.pulled = true;
            }
            Act::LetGo => self.pulled = false,
            Act::Put(x, y) => self.float.at = (x, y),
            Act::Over(over) => self.over = over,
            Act::Scroll { dx, dy } => match self.swipe.scroll(dx, dy, now) {
                Some(Step::On) => asks.push(Ask::Media(Press::Next)),
                Some(Step::Back) => asks.push(Ask::Media(Press::Previous)),
                None => {}
            },
        }
    }

    pub(crate) fn tick(&mut self, dt: f32) -> Pulse {
        Pulse::new(self.float.step(dt), None)
    }
}
