//! The notch on its way out. Closed, it keeps its size and what it shows and slides up through the
//! top edge (`model::slide`); only once it is off the screen does it fold, unseen, ready to open
//! as it always does. What comes along meanwhile (a volume key) waits for that, and opening
//! it again catches it on its way.

use gpui::Context;

use crate::island::trial::{self, Capsule, Close};
use crate::{Island, Mode};
use model::notch::{page_shown, peek_shown};
use model::slide::Slide;
use model::spring::{Spring, SpringConfig, stretched};

/// A notch sliding out, or caught and on its way back.
pub(crate) struct Leaving {
    slide: Slide,
    /// What it shows on its way: the open notch, or the peek.
    from: Mode,
    /// How much of its page or line showed as it left, 0 to 1.
    shown: f32,
    /// How tall it was, or was growing to be: its glass stays as it was.
    reach: f32,
}

/// How the notch is drawn this frame.
pub(super) struct Drawn {
    pub size: (f32, f32),
    /// The room under it for the page capsule.
    pub strip: f32,
    /// How far it has slid up past the edge.
    pub lift: f32,
    /// It is open, or leaves as it was open: the lens stays behind it.
    pub open: bool,
    /// The height its black band is measured on.
    pub reach: f32,
}

/// What a change of mode asks of a notch that shows something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Turn {
    Leave,
    Return,
    /// Spring to the new size where it hangs; or, leaving, carry on, and the new mode comes after.
    Carry,
}

fn turn(on_screen: Mode, leaving: bool, to: Mode) -> Turn {
    match (on_screen, leaving, to) {
        (Mode::Open | Mode::Peek, false, Mode::Hidden) => Turn::Leave,
        (Mode::Open | Mode::Peek, true, Mode::Open) | (Mode::Peek, true, Mode::Peek) => {
            Turn::Return
        }
        // The open notch folds onto the peek under it: a glance's row takes its place.
        (Mode::Open, _, Mode::Peek)
        | (_, true, Mode::Hidden)
        | (_, false, Mode::Open | Mode::Peek)
        | (Mode::Hidden, _, _) => Turn::Carry,
    }
}

impl Island {
    /// On its way out, and not caught.
    pub(super) fn is_leaving(&self) -> bool {
        (self.leaving.as_ref()).is_some_and(|leaving| !leaving.slide.is_returning())
    }

    /// What is on screen: the mode, or what the notch shows while it leaves.
    pub(crate) fn on_screen(&self) -> Mode {
        match &self.leaving {
            Some(leaving) if !leaving.slide.is_returning() => leaving.from,
            Some(_) | None => self.mode,
        }
    }

    /// The mode has changed under a notch that showed `on_screen`: slide out, or come back.
    pub(super) fn leave_or_return(&mut self, on_screen: Mode, cx: &mut Context<Self>) {
        match turn(on_screen, self.is_leaving(), self.mode) {
            Turn::Leave if self.height.value >= 1.0 && trial::close() == Close::Slide => {
                self.leave(on_screen);
            }
            Turn::Return => {
                if let Some(leaving) = &mut self.leaving {
                    leaving.slide.come_back();
                }
                self.let_go(cx);
            }
            Turn::Leave | Turn::Carry => {}
        }
    }

    fn leave(&mut self, from: Mode) {
        let height = self.height.value;
        let shown = match from {
            Mode::Open if self.pager.shown => self.page_share(height, true),
            Mode::Open | Mode::Hidden => 0.0,
            Mode::Peek => self.line_share(height),
        };
        let rides = trial::capsule() == Capsule::Rides;
        let far = height
            + if rides {
                self.pager.strip().max(0.0)
            } else {
                0.0
            };
        let seconds = trial::duration(height);
        let slide = match self.leaving.take() {
            Some(mut leaving) => {
                leaving.slide.leave_again(far, seconds);
                leaving.slide
            }
            None => Slide::leaving(far, seconds),
        };
        self.leaving = Some(Leaving {
            slide,
            from,
            shown,
            reach: self.height.target.max(height),
        });
        // It leaves at the size it has, easing out of any growth it was closed in the middle of.
        for spring in [&mut self.width, &mut self.height] {
            spring.set_config(SpringConfig::FOLD);
            spring.set_target(spring.value);
        }
        if !rides {
            self.pager.show_capsule(false);
        }
    }

    /// Advance the slide; true while it still moves, or something waits for it to be over.
    pub(super) fn step_leaving(&mut self, dt: f32, cx: &mut Context<Self>) -> bool {
        let depth = self.height.value + self.pager.strip().max(0.0);
        let Some(leaving) = &mut self.leaving else {
            return false;
        };
        let moving = leaving.slide.step(dt);
        if leaving.slide.is_returning() {
            if !moving {
                self.leaving = None;
            }
            return moving;
        }
        if !leaving.slide.is_gone(depth) {
            return true;
        }
        self.leaving = None;
        let (width, height) = Mode::Hidden.size();
        self.width = Spring::new(width, SpringConfig::ISLAND);
        self.height = Spring::new(height, SpringConfig::ISLAND);
        self.pager.put_away();
        self.let_go(cx);
        self.retarget();
        self.mode != Mode::Hidden
    }

    /// The HUD and the glances let go of what they kept for the notch to leave with.
    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.hud.let_go();
        self.glance.let_go(cx);
    }

    /// [`Self::let_go`], unless the notch is leaving with it.
    pub(super) fn let_go_unless_leaving(&mut self, cx: &mut Context<Self>) {
        if !self.is_leaving() {
            self.let_go(cx);
        }
    }

    pub(super) fn drawn(&self) -> Drawn {
        let (width, height) = stretched(&self.width, &self.height);
        let (lift, stretch, reach) = match &self.leaving {
            Some(leaving) => (
                leaving.slide.lift(),
                leaving.slide.stretch(),
                leaving.reach.max(self.height.target),
            ),
            None => (0.0, 0.0, self.height.target),
        };
        Drawn {
            size: (width, height + stretch),
            strip: self.pager.strip(),
            lift,
            open: self.on_screen() == Mode::Open,
            reach,
        }
    }

    /// How much of the open notch's page shows in a notch `height` tall. Leaving, it stays as it
    /// was; caught, it is never less than that.
    pub(super) fn page_share(&self, height: f32, opening: bool) -> f32 {
        let floor = self.size_for(Mode::Open).1.min(Mode::Open.size().1);
        let share = page_shown(height, floor, opening);
        match &self.leaving {
            Some(leaving) if !leaving.slide.is_returning() => leaving.shown,
            Some(leaving) if leaving.from == Mode::Open => share.max(leaving.shown),
            Some(_) | None => share,
        }
    }

    /// The same for the peek's line.
    pub(super) fn line_share(&self, height: f32) -> f32 {
        match &self.leaving {
            Some(leaving) if !leaving.slide.is_returning() => leaving.shown,
            Some(_) | None => peek_shown(height, self.size_for(Mode::Peek).1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_leaves_and_opening_catches_it() {
        for from in [Mode::Open, Mode::Peek] {
            assert_eq!(turn(from, false, Mode::Hidden), Turn::Leave);
            assert_eq!(turn(from, true, Mode::Open), Turn::Return);
            assert_eq!(turn(from, true, Mode::Hidden), Turn::Carry, "on its way");
        }
        assert_eq!(turn(Mode::Hidden, false, Mode::Hidden), Turn::Carry);
        assert_eq!(turn(Mode::Hidden, false, Mode::Open), Turn::Carry);
    }

    #[test]
    fn a_drop_waits_for_the_open_notch_to_leave_and_catches_a_drop_that_leaves() {
        assert_eq!(turn(Mode::Open, true, Mode::Peek), Turn::Carry);
        assert_eq!(turn(Mode::Peek, true, Mode::Peek), Turn::Return);
    }

    #[test]
    fn the_open_notch_folds_onto_a_running_download_where_it_hangs() {
        assert_eq!(turn(Mode::Open, false, Mode::Peek), Turn::Carry);
        assert_eq!(turn(Mode::Peek, false, Mode::Peek), Turn::Carry);
    }
}
