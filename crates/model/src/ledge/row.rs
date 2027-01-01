//! How the ledge's chips move: one that lands springs in where it belongs, one that leaves springs out where
//! it was, and the chips after it glide up to close the gap. The chips before it never move. Nothing
//! moves while the row is off screen: what left is gone when it next shows, and what landed springs
//! in then.

use std::path::Path;

use super::item::{Item, same_path};
use super::pages::page_of;
use crate::spring::{Spring, SpringConfig};

/// Critically damped, so the chips stop where they belong without bouncing.
pub const GLIDE: SpringConfig = SpringConfig {
    stiffness: 300.0,
    damping: 34.6,
    mass: 1.0,
};
/// Where a chip's size rests once it is all the way in.
const FULL: f32 = 100.0;
/// Files that land together come in this many seconds apart, from the left of their page.
const STAGGER: f32 = 0.035;
/// As far as one frame takes the wait, as it does a spring.
const MAX_FRAME: f32 = 1.0 / 30.0;

/// A chip as the row draws it.
#[derive(Clone, Debug)]
pub struct Chip {
    item: Item,
    /// Its left edge in the row.
    at: Spring,
    size: Spring,
    /// Seconds until it comes in.
    wait: f32,
}

impl Chip {
    fn landing(item: Item, left: f32, wait: f32) -> Self {
        let mut size = Spring::new(0.0, SpringConfig::OPEN);
        size.set_target(FULL);
        Self {
            item,
            at: Spring::new(left, GLIDE),
            size,
            wait,
        }
    }

    /// Out from where it is, at the size it has.
    fn leave(mut self) -> Self {
        self.at = Spring::new(self.at.value, GLIDE);
        self.size.set_config(SpringConfig::FOLD);
        self.size.set_target(0.0);
        self.wait = 0.0;
        self
    }

    fn come_back(mut self) -> Self {
        self.size.set_config(SpringConfig::OPEN);
        self.size.set_target(FULL);
        self
    }

    pub fn item(&self) -> &Item {
        &self.item
    }

    pub fn left(&self) -> f32 {
        self.at.value
    }

    /// How far in it is: 0 to 1, and a little past it as it lands.
    pub fn grown(&self) -> f32 {
        self.size.value / FULL
    }

    fn step(&mut self, dt: f32) -> bool {
        let gliding = self.at.step(dt);
        if self.wait > 0.0 {
            self.wait -= dt.clamp(0.0, MAX_FRAME);
            return true;
        }
        self.size.step(dt) | gliding
    }
}

pub struct Row {
    /// From one chip's left edge to the next one's.
    pitch: f32,
    /// The ledge's chips, in its order.
    here: Vec<Chip>,
    /// Chips that have left the ledge and are on their way out.
    leaving: Vec<Chip>,
}

impl Row {
    pub fn new(pitch: f32) -> Self {
        Self {
            pitch,
            here: Vec::new(),
            leaving: Vec::new(),
        }
    }

    pub fn here(&self) -> &[Chip] {
        &self.here
    }

    pub fn leaving(&self) -> &[Chip] {
        &self.leaving
    }

    /// The ledge holds `items` now.
    pub fn sync(&mut self, items: &[Item], on_screen: bool) {
        let mut before = std::mem::take(&mut self.here);
        // How many have landed on the page so far.
        let (mut page, mut landed) = (0, 0);
        for (index, item) in items.iter().enumerate() {
            if page_of(index) != page {
                (page, landed) = (page_of(index), 0);
            }
            let left = index as f32 * self.pitch;
            let chip = match take(&mut before, |chip| same_path(&chip.item.path, &item.path)) {
                Some(mut chip) => {
                    chip.item = item.clone();
                    chip.at.set_target(left);
                    chip
                }
                None => self.land(item, left, landed as f32 * STAGGER),
            };
            if chip.wait > 0.0 || chip.size.value == 0.0 {
                landed += 1;
            }
            self.here.push(chip);
        }
        self.leaving.extend(before.into_iter().map(Chip::leave));
        if !on_screen {
            self.settle();
        }
    }

    /// Back where it was before it was all the way out, a chip comes in again from the size it has.
    fn land(&mut self, item: &Item, left: f32, wait: f32) -> Chip {
        let back = take(&mut self.leaving, |chip| {
            same_path(&chip.item.path, &item.path) && (chip.at.value - left).abs() < 1.0
        });
        match back {
            Some(chip) => Chip {
                item: item.clone(),
                ..chip.come_back()
            },
            None => Chip::landing(item.clone(), left, wait),
        }
    }

    /// The file at `from` is at `to` now: its chip stays as it is.
    pub fn rename(&mut self, from: &Path, to: &Path) {
        for chip in &mut self.here {
            if same_path(&chip.item.path, from) {
                chip.item.path = to.to_path_buf();
            }
        }
    }

    /// Every chip all the way in, as a ledge restored from disk shows.
    pub fn fill(&mut self) {
        for chip in &mut self.here {
            chip.size = Spring::new(FULL, SpringConfig::OPEN);
            chip.wait = 0.0;
        }
    }

    fn settle(&mut self) {
        self.leaving.clear();
        for chip in &mut self.here {
            chip.at = Spring::new(chip.at.target, GLIDE);
        }
    }

    /// Advance by `dt` seconds; true while a chip still moves.
    pub fn step(&mut self, dt: f32, on_screen: bool) -> bool {
        if !on_screen {
            self.settle();
            return false;
        }
        self.leaving.retain_mut(|chip| chip.step(dt));
        let moving = (self.here.iter_mut()).fold(false, |moving, chip| chip.step(dt) | moving);
        moving || !self.leaving.is_empty()
    }
}

fn take(chips: &mut Vec<Chip>, is_it: impl Fn(&Chip) -> bool) -> Option<Chip> {
    let at = chips.iter().position(is_it)?;
    Some(chips.remove(at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledge::{Kind, Ledge};
    use crate::test_paths::hosts;

    const PITCH: f32 = 110.0;
    const FRAME: f32 = 1.0 / 120.0;

    fn ledge(names: &[&str]) -> Ledge {
        let mut ledge = Ledge::default();
        ledge.add(hosts(names));
        ledge
    }

    fn settled(ledge: &Ledge) -> Row {
        let mut row = Row::new(PITCH);
        row.sync(ledge.items(), false);
        row.fill();
        assert!(!row.step(FRAME, true), "a restored row is still");
        row
    }

    fn lefts(row: &Row) -> Vec<f32> {
        row.here().iter().map(Chip::left).collect()
    }

    fn run(row: &mut Row, mut each: impl FnMut(&Row)) {
        let mut frames = 0;
        while row.step(FRAME, true) {
            each(row);
            frames += 1;
            assert!(frames < 240, "never came to rest");
        }
    }

    #[test]
    fn files_that_land_spring_in_and_move_no_other() {
        let mut ledge = ledge(&[r"C:\a", r"C:\b"]);
        let mut row = settled(&ledge);
        ledge.add(hosts(&[r"C:\c", r"C:\d", r"C:\e"]));
        row.sync(ledge.items(), true);
        let grown = |row: &Row| -> Vec<f32> { row.here().iter().map(Chip::grown).collect() };
        assert_eq!(grown(&row), [1.0, 1.0, 0.0, 0.0, 0.0]);
        for _ in 0..6 {
            row.step(FRAME, true);
        }
        let early = grown(&row);
        assert!(early[2] > early[3], "one after another: {early:?}");
        assert_eq!(early[2], early[4], "the next page's first with this one's");
        let mut most: f32 = 0.0;
        run(&mut row, |row| {
            assert_eq!(lefts(row), [0.0, 110.0, 220.0, 330.0, 440.0]);
            most = most.max(row.here()[2].grown());
        });
        assert!((1.05..1.15).contains(&most), "a little past it: {most}");
        assert_eq!(grown(&row), [1.0; 5]);
    }

    #[test]
    fn a_file_that_leaves_springs_out_in_place_and_the_rest_close_up() {
        let mut ledge = ledge(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d", r"C:\e"]);
        let mut row = settled(&ledge);
        ledge.remove(1);
        row.sync(ledge.items(), true);
        assert_eq!(lefts(&row), [0.0, 220.0, 330.0, 440.0]);
        let mut last = lefts(&row);
        run(&mut row, |row| {
            let now = lefts(row);
            assert_eq!(now[0], 0.0, "the chips before it stay");
            assert!(now.iter().zip(&last).all(|(now, last)| now <= last));
            assert!(now[1] >= 110.0, "no bounce");
            last = now;
            for chip in row.leaving() {
                assert_eq!((chip.left(), chip.item().name()), (110.0, "b".into()));
            }
        });
        assert_eq!(lefts(&row), [0.0, 110.0, 220.0, 330.0]);
        assert!(row.leaving().is_empty());

        ledge.clear();
        row.sync(ledge.items(), true);
        assert!(row.here().is_empty());
        assert_eq!(row.leaving().len(), 4);
        run(&mut row, |_| {});
        assert!(row.leaving().is_empty());
    }

    #[test]
    fn a_file_back_before_it_is_out_grows_from_the_size_it_has() {
        let mut ledge = ledge(&[r"C:\a", r"C:\b"]);
        let mut row = settled(&ledge);
        let leave = |row: &mut Row, ledge: &mut Ledge, index| {
            ledge.remove(index);
            row.sync(ledge.items(), true);
            for _ in 0..8 {
                row.step(FRAME, true);
            }
        };
        leave(&mut row, &mut ledge, 1);
        let size = row.leaving()[0].grown();
        assert!((0.2..0.9).contains(&size), "part way: {size}");
        ledge.add(hosts(&[r"C:\b"]));
        row.sync(ledge.items(), true);
        assert!(row.leaving().is_empty());
        assert_eq!(row.here()[1].grown(), size);
        run(&mut row, |_| {});

        // Back in another place, it lands there while it goes from here.
        leave(&mut row, &mut ledge, 0);
        ledge.add(hosts(&[r"C:\a"]));
        row.sync(ledge.items(), true);
        assert_eq!(row.leaving()[0].left(), 0.0);
        assert_eq!((row.here()[1].left(), row.here()[1].grown()), (110.0, 0.0));
    }

    #[test]
    fn off_screen_what_left_is_gone_and_what_landed_waits() {
        let mut ledge = ledge(&[r"C:\a", r"C:\b"]);
        let mut row = settled(&ledge);
        ledge.remove(0);
        ledge.add(hosts(&[r"C:\c"]));
        row.sync(ledge.items(), false);
        assert!(row.leaving().is_empty());
        assert_eq!(lefts(&row), [0.0, 110.0]);
        assert!(!row.step(FRAME, false), "nothing to draw");
        assert_eq!(row.here()[1].grown(), 0.0);
        assert!(row.step(FRAME, true));
        assert!(row.here()[1].grown() > 0.0);
    }

    #[test]
    fn a_renamed_or_resolved_file_stays_as_it_is() {
        let mut ledge = ledge(&[r"C:\a", r"C:\b"]);
        let mut row = settled(&ledge);
        let [from, to] = [&hosts(&[r"C:\a"])[0], &hosts(&[r"C:\z"])[0]];
        row.rename(from, to);
        ledge.rename(from, to.clone());
        ledge.resolve_kinds([(to.clone(), false, Some(7))]);
        row.sync(ledge.items(), true);
        assert!(!row.step(FRAME, true));
        let item = row.here()[0].item();
        assert_eq!((item.name(), item.kind), ("z".into(), Kind::File));
    }
}
