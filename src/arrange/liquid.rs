//! The ring in clear glass, where the lens can be had. *Petals*: a petal a side, each showing the
//! place it is for, and a drop in the accent that flows from the middle into the one pointed at.
//! *Map* (`BREVE_ARRANGE=map`, to try): the screen in small as four panes round the window's icon,
//! and the drop flows over as much of it as the window will take.

use std::f32::consts::TAU;

use gpui::{AnyElement, Glass, ObjectFit, Pixels, Point, canvas, div, img, point, prelude::*, px};

use super::paint::faded;
use super::{Hold, ICON};
use crate::backdrop::A_FRAME_BEHIND;
use crate::config::ArrangeLook;
use crate::quick_convert::petal;
use model::arrange::{Edges, Session, Slot, middle, turned_to};
use model::float::Rect;
use model::glide::{Glide, Place};
use model::panes::Panes;
use model::petal::{Floating, Wedge, flowing, polar};
use model::spring::{Spring, SpringConfig};

/// The petals: the round one in the middle, their band, half the gap between two and their corners.
const HUB: f32 = 34.0;
const BAND: (f32, f32) = (41.0, 94.0);
const HALF_GAP: f32 = 2.0;
const CORNER: f32 = 14.0;
/// How far they run into the middle as they leave it.
const JOINS: f32 = 22.0;
/// The map: the most it is wide and tall, its middle, and its icon.
const MAP: (f32, f32) = (216.0, 150.0);
const MAP_HUB: f32 = 22.0;
const MAP_ICON: f32 = 28.0;
/// The drop as it leaves the middle of the map, in hundredths of it.
const SMALL: [f32; 4] = [46.0, 44.0, 54.0, 56.0];
/// How far in the drop bends, and how much of the accent is in it.
const BEND: f32 = 12.0;
const ACCENT: f32 = 0.62;

const LIT: SpringConfig = SpringConfig {
    stiffness: 700.0,
    damping: 53.0,
    mass: 1.0,
};
const FULL: f32 = 100.0;

pub(super) struct Liquid {
    look: ArrangeLook,
    /// The drop: across, its sides' angles in hundredths of a radian; down, how far out of the
    /// middle its inner and outer sides are, 0 to 100.
    drop: Glide,
    /// How much of the accent shows, 0 to 100.
    lit: Spring,
    /// The drop on the map, in hundredths of it, and where it is going.
    place: Edges,
    to: [f32; 4],
    /// Half the map's size.
    map: (f32, f32),
    /// The drop as the lens was last given it.
    given: Vec<(f32, f32)>,
}

/// What the lens draws: a box round the ring's middle, and what is in it instead of a panel.
pub(super) struct Behind {
    pub half: (f32, f32),
    pub petals: Option<Floating>,
}

/// `rect`'s sides as shares of `work`.
fn shares(rect: Rect, work: Rect) -> [f32; 4] {
    let share = |at: i32, start: i32, end: i32| (at - start) as f32 / (end - start).max(1) as f32;
    [
        share(rect.left, work.left, work.right),
        share(rect.top, work.top, work.bottom),
        share(rect.right, work.left, work.right),
        share(rect.bottom, work.top, work.bottom),
    ]
    .map(|side| side.clamp(0.0, 1.0))
}

impl Liquid {
    pub(super) fn new(look: ArrangeLook, session: &Session) -> Self {
        let work = session.ring_screen().1.work;
        let size = |from: i32, to: i32| (to - from).max(1) as f32;
        let (width, height) = (size(work.left, work.right), size(work.top, work.bottom));
        let fit = (MAP.0 / width).min(MAP.1 / height) / 2.0;
        Self {
            look,
            drop: Glide::new(Place::default()),
            lit: Spring::new(0.0, LIT),
            place: Edges::new(SMALL),
            to: SMALL,
            map: (width * fit, height * fit),
            given: Vec::new(),
        }
    }

    /// How far it reaches from its middle.
    pub(super) fn reach(&self) -> f32 {
        match self.look {
            ArrangeLook::Petals => BAND.1 + 2.0,
            ArrangeLook::Map => self.map.0.max(self.map.1) + 2.0,
        }
    }

    /// Send the drop where the hold now has it go.
    pub(super) fn aim(&mut self, session: &Session) {
        let placement = session.placement();
        (self.lit).set_target(placement.map_or(0.0, |_| FULL));
        let work = session.target_screen().1.work;
        self.to = placement.map_or(SMALL, |to| shares(to.rect(), work).map(|side| side * FULL));
        self.place.glide_to(self.to);

        let now = self.drop.place();
        let Some(sector) = session.slot().and_then(Slot::sector) else {
            return self.drop.to(Place {
                top: 0.0,
                height: 0.0,
                ..now
            });
        };
        let width = TAU * FULL / 8.0;
        let near = now.top + now.height < 12.0;
        let from = (now.left + now.width / 2.0) / FULL;
        let angle = match near {
            true => middle(sector),
            false => turned_to(from, middle(sector)),
        };
        let to = Place {
            left: angle * FULL - width / 2.0,
            top: FULL,
            width,
            height: 0.0,
        };
        // Still in the middle, it sets off the way it is to go rather than turning there.
        if near {
            self.drop = Glide::new(Place {
                top: now.top,
                height: now.height,
                ..to
            });
        }
        self.drop.to(to);
    }

    pub(super) fn step(&mut self, dt: f32) -> bool {
        self.drop.step(dt) | self.lit.step(dt) | self.place.step(dt)
    }

    /// The drop's outline from the middle, on a ring `share` of its size.
    fn outline(&self, share: f32) -> Vec<(f32, f32)> {
        let place = self.drop.place();
        let sides = (place.left / FULL, (place.left + place.width) / FULL);
        let out = (place.top / FULL, (place.top + place.height) / FULL);
        match self.look {
            ArrangeLook::Petals => {
                let wedge = Wedge {
                    from: sides.0,
                    to: sides.1,
                    inner: BAND.0 * share,
                    outer: BAND.1 * share,
                    half_gap: HALF_GAP * share,
                    corner: CORNER * share,
                };
                flowing(wedge.grown(share), (HUB + 1.0) * share, out)
            }
            ArrangeLook::Map => {
                (self.panes(share)).drop(self.place.sides().map(|side| side / FULL))
            }
        }
    }

    fn panes(&self, share: f32) -> Panes {
        Panes {
            half: (self.map.0 * share, self.map.1 * share),
            half_gap: HALF_GAP * share,
            corner: CORNER * share,
            middle: MAP_HUB * share,
        }
    }

    /// What the lens is to draw round the middle of a ring `share` of its size, and the drop to draw
    /// with it, where it is a frame behind.
    pub(super) fn behind(&mut self, share: f32) -> (Behind, Vec<(f32, f32)>) {
        let held = self.outline(share);
        let given = std::mem::replace(&mut self.given, held.clone());
        let drawn = match A_FRAME_BEHIND && !given.is_empty() {
            true => given,
            false => held.clone(),
        };
        let between = |from: f32, to: f32| (from + (to - from) * share) * share;
        let place = self.drop.place();
        let moving = 1.0 - (place.top / FULL).clamp(0.0, 1.0);
        let petals = match self.look {
            ArrangeLook::Petals => Floating {
                count: 8,
                turn: 0.0,
                band: (between(8.0, BAND.0), between(HUB - 4.0, BAND.1)),
                half_gap: HALF_GAP * share,
                corner: CORNER * share,
                middle: HUB * share,
                joins: JOINS * (1.0 - share.min(1.0)),
                held,
                runs: 12.0 * (1.0 - (2.0 * moving - 1.0).abs()).max(0.0),
                panes: (0.0, 0.0),
            },
            ArrangeLook::Map => {
                let Panes {
                    half,
                    half_gap,
                    corner,
                    middle,
                } = self.panes(share);
                let left = (self.place.sides().iter().zip(self.to))
                    .map(|(at, to)| (at - to).abs())
                    .fold(0.0, f32::max);
                Floating {
                    count: 0,
                    turn: 0.0,
                    band: (0.0, 0.0),
                    half_gap,
                    corner,
                    middle,
                    joins: JOINS * (1.0 - share.min(1.0)),
                    held,
                    runs: 10.0 * (left / 20.0).min(1.0),
                    panes: half,
                }
            }
        };
        let half = self.reach() * share;
        let behind = Behind {
            half: (half, half),
            petals: Some(petals),
        };
        (behind, drawn)
    }

    /// What is drawn over the lens, round `centre`.
    pub(super) fn content(
        &self,
        hold: &Hold,
        centre: Point<Pixels>,
        share: f32,
        drop: Vec<(f32, f32)>,
    ) -> Vec<AnyElement> {
        let shown = ((share - 0.45) / 0.4).clamp(0.0, 1.0);
        let session = &hold.session;
        let lit = (self.lit.value / FULL).clamp(0.0, 1.0);
        let corners: Vec<_> = (drop.iter())
            .map(|(x, y)| point(centre.x + px(*x), centre.y + px(*y)))
            .collect();
        let lens = Glass::default()
            .outline(corners.iter().copied())
            .corner_radius(px(BEND))
            .opacity(shown * lit);
        let face = faded(hold.accent, ACCENT * lit * shown);
        let fill = canvas(
            |_, _, _| {},
            move |_, (), window, _| petal::fill(&corners, face.into(), window),
        )
        .absolute()
        .size_full();
        let placed = session.placement().map(|to| {
            let work = session.target_screen().1.work;
            shares(to.rect(), work)
        });
        let side = session.slot().and_then(Slot::sector);
        let mut parts = vec![fill.into_any_element()];
        if self.look == ArrangeLook::Map {
            parts.push(lens.into_any_element());
            parts.extend(app_icon(hold, centre, MAP_ICON, shown));
            return parts;
        }
        let out = (BAND.0 + BAND.1) / 2.0 * share;
        for (sector, slot) in Slot::ROUND.iter().enumerate() {
            let first = slot.spots().first().and_then(|spot| spot.share());
            let own = first.map(|share| [share.0, share.1, share.2, share.3]);
            let sides = placed.filter(|_| side == Some(sector)).or(own);
            let (x, y) = polar(out, middle(sector));
            let at = point(centre.x + px(x), centre.y + px(y));
            let alpha = if side == Some(sector) { 1.0 } else { 0.72 };
            parts.extend(sides.map(|sides| glyph(sides, at, alpha * shown)));
        }
        parts.push(lens.into_any_element());
        parts.extend(self.hub(hold, centre, shown, placed.filter(|_| side.is_none())));
        parts
    }

    /// The middle: the window's icon, or the place picked with no side.
    fn hub(
        &self,
        hold: &Hold,
        centre: Point<Pixels>,
        shown: f32,
        placed: Option<[f32; 4]>,
    ) -> Option<AnyElement> {
        match placed {
            Some(sides) => Some(glyph(sides, centre, shown)),
            None => app_icon(hold, centre, ICON, shown),
        }
    }
}

/// The window's icon, its middle at `at`.
fn app_icon(hold: &Hold, at: Point<Pixels>, side: f32, shown: f32) -> Option<AnyElement> {
    let icon = img(hold.icon.clone()?)
        .absolute()
        .left(at.x - px(side / 2.0))
        .top(at.y - px(side / 2.0))
        .size(px(side))
        .object_fit(ObjectFit::Contain)
        .opacity(shown);
    Some(icon.into_any_element())
}

/// A screen with a place on it, its middle at `at`.
fn glyph(sides: [f32; 4], at: Point<Pixels>, shown: f32) -> AnyElement {
    const SIZE: (f32, f32) = (27.0, 18.0);
    const ROOM: f32 = 2.5;
    let [left, top, right, bottom] = sides;
    let room = (SIZE.0 - 2.0 * ROOM - 2.0, SIZE.1 - 2.0 * ROOM - 2.0);
    div()
        .absolute()
        .left(at.x - px(SIZE.0 / 2.0))
        .top(at.y - px(SIZE.1 / 2.0))
        .w(px(SIZE.0))
        .h(px(SIZE.1))
        .rounded(px(5.0))
        .border_1()
        .border_color(faded(0xffffff, 0.55))
        .opacity(shown)
        .child(
            div()
                .absolute()
                .left(px(ROOM + left * room.0))
                .top(px(ROOM + top * room.1))
                .w(px(((right - left) * room.0).max(2.0)))
                .h(px(((bottom - top) * room.1).max(2.0)))
                .rounded(px(2.0))
                .bg(faded(0xffffff, 1.0)),
        )
        .into_any_element()
}
