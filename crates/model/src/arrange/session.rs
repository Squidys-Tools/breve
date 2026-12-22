//! One hold of the key: the window it arranges, the screens there are, and the place picked.

use super::ring::{Aim, aim};
use super::{Past, Slot, Spot, centred, size};
use crate::float::Rect;

/// How close a window is to a place to count as already there, logical pixels: a terminal sizes
/// itself in whole characters.
const THERE: f32 = 24.0;

/// The window to arrange.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// Its handle, as a number.
    pub id: usize,
    /// As it is seen, without the invisible borders Windows gives it.
    pub frame: Rect,
    /// Where it is when not maximized.
    pub restored: Rect,
    pub maximized: bool,
    pub resizable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub area: Rect,
    /// Less the taskbar and panels.
    pub work: Rect,
    pub scale: f32,
}

/// Where a window is to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Maximized by the system, on the screen with this work area.
    Maximized(Rect),
    Frame(Rect),
}

impl Placement {
    pub fn rect(self) -> Rect {
        match self {
            Placement::Maximized(rect) | Placement::Frame(rect) => rect,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    /// A slot, and which of its sizes.
    Slot(Slot, usize),
    /// Back to this frame.
    Restore(Rect),
    /// The same place on another screen.
    Screen,
}

#[derive(Clone, Debug)]
pub struct Session {
    window: Window,
    screens: Vec<Screen>,
    /// The screen the ring is on, the window's own, and the one the window is to go to.
    ring: usize,
    home: usize,
    to: usize,
    /// Between windows and round the screen, logical pixels.
    gap: f32,
    aim: Aim,
    choice: Option<Choice>,
}

impl Session {
    /// For `window`, with the ring at `pointer`. None without a screen.
    pub fn new(
        window: Window,
        screens: Vec<Screen>,
        pointer: (i32, i32),
        gap: f32,
    ) -> Option<Self> {
        let home = (0..screens.len()).max_by_key(|&at| shared(window.frame, screens[at].area))?;
        let ring = (screens.iter())
            .position(|screen| holds(screen.area, pointer))
            .unwrap_or(home);
        Some(Self {
            window,
            screens,
            ring,
            home,
            to: home,
            gap,
            aim: Aim::Nothing,
            choice: None,
        })
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    /// The screen the ring is on.
    pub fn ring_screen(&self) -> (usize, Screen) {
        (self.ring, self.screens[self.ring])
    }

    /// The screen the window is to go to.
    pub fn target_screen(&self) -> (usize, Screen) {
        (self.to, self.screens[self.to])
    }

    /// The slot picked, for the ring to light.
    pub fn slot(&self) -> Option<Slot> {
        match self.choice {
            Some(Choice::Slot(slot, _)) => Some(slot),
            Some(Choice::Restore(_) | Choice::Screen) | None => None,
        }
    }

    /// Pick `slot`; again, its next size. A window already in one of its places starts at the
    /// size after that one, so a quick press on an arranged window always changes it.
    pub fn pick(&mut self, slot: Slot) {
        let spots = slot.spots();
        let step = match self.choice {
            Some(Choice::Slot(picked, step)) if picked == slot => step + 1,
            Some(Choice::Slot(_, _) | Choice::Restore(_) | Choice::Screen) | None => {
                (spots.iter().position(|spot| self.is_in(*spot))).map_or(0, |at| at + 1)
            }
        };
        self.choice = Some(Choice::Slot(slot, step % spots.len()));
    }

    /// The pointer is `offset` (logical pixels) from where the ring opened. Only pointing at
    /// something else changes what is picked, so a hand resting on the mouse doesn't undo a key.
    /// True if it did.
    pub fn point(&mut self, offset: (f32, f32)) -> bool {
        let aim = aim(offset);
        if aim == self.aim {
            return false;
        }
        self.aim = aim;
        match aim {
            Aim::Nothing => {
                self.choice = None;
                self.to = self.home;
            }
            // The pointer arranges on the screen it is on.
            Aim::Fill => {
                self.to = self.ring;
                self.pick(Slot::Fill);
            }
            Aim::Side(sector) => {
                self.to = self.ring;
                self.pick(Slot::ROUND[sector % Slot::ROUND.len()]);
            }
        }
        true
    }

    /// A click: the next size of what is picked.
    pub fn step(&mut self) {
        if let Some(slot) = self.slot() {
            self.pick(slot);
        }
    }

    /// Back to where the window was before it was arranged, if `past` knows.
    pub fn restore(&mut self, past: &Past) {
        if let Some(original) = past.original(&self.window) {
            let at = (0..self.screens.len())
                .max_by_key(|&at| shared(original, self.screens[at].area))
                .unwrap_or(self.home);
            self.to = at;
            self.choice = Some(Choice::Restore(original));
        }
    }

    /// To the next screen, or the one before: in the place picked, or else the one it has.
    pub fn next_screen(&mut self, back: bool) {
        let count = self.screens.len();
        if count < 2 {
            return;
        }
        self.to = (self.to + if back { count - 1 } else { 1 }) % count;
        self.choice = match self.choice {
            Some(Choice::Slot(slot, step)) => Some(Choice::Slot(slot, step)),
            Some(Choice::Restore(_) | Choice::Screen) | None => Some(Choice::Screen),
        };
    }

    /// Whether letting go puts the window back rather than arranging it.
    pub fn restores(&self) -> bool {
        match self.choice {
            Some(Choice::Restore(_)) => true,
            Some(Choice::Slot(_, _) | Choice::Screen) | None => false,
        }
    }

    /// Where the window is to go, if anywhere is picked.
    pub fn placement(&self) -> Option<Placement> {
        Some(match self.choice? {
            Choice::Slot(slot, step) => self.at(slot.spots()[step], self.screens[self.to]),
            Choice::Restore(original) => Placement::Frame(original),
            Choice::Screen => self.carried(),
        })
    }

    fn at(&self, spot: Spot, screen: Screen) -> Placement {
        let gap = (self.gap * screen.scale).round() as i32;
        let own = size(self.window.restored);
        let frame = spot.frame(screen.work, own, gap);
        if !self.window.resizable {
            return Placement::Frame(centred(own, frame));
        }
        if spot == Spot::Full && gap == 0 {
            return Placement::Maximized(screen.work);
        }
        Placement::Frame(frame)
    }

    /// The same share of the next screen as the window has of its own.
    fn carried(&self) -> Placement {
        let (from, to) = (self.screens[self.home].work, self.screens[self.to].work);
        if self.window.maximized {
            return Placement::Maximized(to);
        }
        let frame = self.window.frame;
        let across = |at: i32| carry(at, (from.left, from.right), (to.left, to.right));
        let down = |at: i32| carry(at, (from.top, from.bottom), (to.top, to.bottom));
        let carried = Rect {
            left: across(frame.left),
            top: down(frame.top),
            right: across(frame.right),
            bottom: down(frame.bottom),
        };
        Placement::Frame(if self.window.resizable {
            carried
        } else {
            centred(size(frame), carried)
        })
    }

    /// Whether the window already is at `spot` of the screen it is to go to.
    fn is_in(&self, spot: Spot) -> bool {
        let screen = self.screens[self.to];
        let slack = (THERE * screen.scale).round() as i32;
        let (now, there) = (self.window.frame, self.at(spot, screen).rect());
        [
            now.left - there.left,
            now.top - there.top,
            now.right - there.right,
            now.bottom - there.bottom,
        ]
        .iter()
        .all(|off| off.abs() <= slack)
    }
}

/// `at` within `from`, as the same share of `to`, kept inside it.
fn carry(at: i32, from: (i32, i32), to: (i32, i32)) -> i32 {
    let share = (at - from.0) as f32 / (from.1 - from.0).max(1) as f32;
    to.0 + ((to.1 - to.0) as f32 * share.clamp(0.0, 1.0)).round() as i32
}

/// The area `a` and `b` share.
fn shared(a: Rect, b: Rect) -> i64 {
    let side = |low: i32, high: i32| i64::from((high - low).max(0));
    side(a.left.max(b.left), a.right.min(b.right)) * side(a.top.max(b.top), a.bottom.min(b.bottom))
}

fn holds(area: Rect, (x, y): (i32, i32)) -> bool {
    (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    const FRAME: Rect = Rect {
        left: 300,
        top: 200,
        right: 1100,
        bottom: 800,
    };

    fn window(frame: Rect) -> Window {
        Window {
            id: 1,
            frame,
            restored: frame,
            maximized: false,
            resizable: true,
        }
    }

    fn screens() -> Vec<Screen> {
        vec![
            Screen {
                area: rect(0, 0, 1920, 1080),
                work: rect(0, 0, 1920, 1040),
                scale: 1.0,
            },
            Screen {
                area: rect(1920, 0, 5760, 2160),
                work: rect(1920, 0, 5760, 2080),
                scale: 2.0,
            },
        ]
    }

    fn session(window: Window) -> Session {
        Session::new(window, screens(), (500, 500), 0.0).unwrap()
    }

    fn picked(session: &mut Session, slot: Slot) -> Rect {
        session.pick(slot);
        session.placement().unwrap().rect()
    }

    #[test]
    fn nothing_picked_leaves_the_window_alone() {
        assert_eq!(session(window(FRAME)).placement(), None);
    }

    #[test]
    fn picking_a_side_again_goes_round_its_sizes() {
        let mut session = session(window(FRAME));
        assert_eq!(picked(&mut session, Slot::Left), rect(0, 0, 960, 1040));
        assert_eq!(picked(&mut session, Slot::Left), rect(0, 0, 640, 1040));
        assert_eq!(picked(&mut session, Slot::Left), rect(0, 0, 1280, 1040));
        assert_eq!(picked(&mut session, Slot::Left), rect(0, 0, 960, 1040));
    }

    #[test]
    fn a_window_already_there_goes_on_to_the_next_size() {
        // A terminal a few pixels short of its half.
        let mut session = session(window(rect(0, 0, 948, 1030)));
        assert_eq!(picked(&mut session, Slot::Left).right, 640);
        assert_eq!(picked(&mut session, Slot::Right).left, 960);
    }

    #[test]
    fn filling_the_screen_is_the_systems_maximize_unless_there_is_a_gap() {
        let mut session = session(window(FRAME));
        session.pick(Slot::Fill);
        let work = rect(0, 0, 1920, 1040);
        assert_eq!(session.placement(), Some(Placement::Maximized(work)));
        let mut gapped = Session::new(window(FRAME), screens(), (500, 500), 8.0).unwrap();
        gapped.pick(Slot::Fill);
        let inside = rect(8, 8, 1912, 1032);
        assert_eq!(gapped.placement(), Some(Placement::Frame(inside)));
    }

    #[test]
    fn the_pointer_picks_and_a_resting_hand_does_not_undo_a_key() {
        let mut session = session(window(FRAME));
        assert!(session.point((60.0, 0.0)));
        assert_eq!(session.slot(), Some(Slot::Right));
        session.pick(Slot::Top);
        assert!(!session.point((62.0, 1.0)));
        assert_eq!(session.slot(), Some(Slot::Top));
        assert!(session.point((0.0, 0.0)));
        assert_eq!(session.placement(), None);
    }

    #[test]
    fn a_click_steps_what_is_picked() {
        let mut session = session(window(FRAME));
        session.step();
        assert_eq!(session.placement(), None);
        session.point((60.0, 0.0));
        session.step();
        assert_eq!(session.placement().unwrap().rect().left, 1280);
    }

    #[test]
    fn keys_keep_to_the_windows_screen_and_the_pointer_to_its_own() {
        let on_second = (3000, 500);
        let mut session = Session::new(window(FRAME), screens(), on_second, 0.0).unwrap();
        assert_eq!(picked(&mut session, Slot::Left), rect(0, 0, 960, 1040));
        session.point((60.0, 0.0));
        let right = session.placement().unwrap().rect();
        assert_eq!(right, rect(3840, 0, 5760, 2080));
    }

    #[test]
    fn the_next_screen_takes_the_same_share_or_the_place_picked() {
        let mut session = session(window(rect(960, 0, 1920, 1040)));
        session.next_screen(false);
        let carried = session.placement().unwrap().rect();
        assert_eq!(carried, rect(3840, 0, 5760, 2080));
        session.next_screen(false);
        session.pick(Slot::Top);
        session.next_screen(true);
        let top = session.placement().unwrap().rect();
        assert_eq!(top, rect(1920, 0, 5760, 1040));
    }

    #[test]
    fn a_window_of_fixed_size_is_moved_but_not_resized() {
        let mut session = session(Window {
            resizable: false,
            ..window(FRAME)
        });
        let placed = picked(&mut session, Slot::Left);
        assert_eq!(size(placed), size(FRAME));
        assert_eq!((placed.left + placed.right) / 2, 480);
        session.pick(Slot::Fill);
        assert!(matches!(session.placement(), Some(Placement::Frame(_))));
    }

    #[test]
    fn restoring_goes_back_only_when_the_past_is_known() {
        let mut past = Past::default();
        let left = window(rect(0, 0, 960, 1040));
        let mut session = session(left);
        session.restore(&past);
        assert_eq!(session.placement(), None);
        past.arranged(&window(FRAME), left.frame);
        session.restore(&past);
        assert!(session.restores());
        assert_eq!(session.placement(), Some(Placement::Frame(FRAME)));
    }
}
