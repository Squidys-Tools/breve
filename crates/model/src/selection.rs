//! Which chips on the ledge are picked, as in Explorer: Ctrl-click picks one or puts it back,
//! Shift-click picks the run from the last one Ctrl-clicked. Held by path, so it follows the
//! files as chips come and go; `Ledge` keeps it to what is still parked.

use std::path::{Path, PathBuf};

use crate::ledge::{Item, same_path};

#[derive(Default, Debug)]
pub struct Selection {
    picked: Vec<PathBuf>,
    /// Where a Shift-click's run starts.
    anchor: Option<PathBuf>,
}

impl Selection {
    pub fn contains(&self, path: &Path) -> bool {
        self.picked.iter().any(|p| same_path(p, path))
    }

    pub fn is_empty(&self) -> bool {
        self.picked.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.picked.clear();
        self.anchor = None;
    }

    pub(crate) fn toggle(&mut self, items: &[Item], index: usize) {
        let Some(item) = items.get(index) else {
            return;
        };
        if self.contains(&item.path) {
            self.picked.retain(|p| !same_path(p, &item.path));
        } else {
            self.picked.push(item.path.clone());
        }
        self.anchor = Some(item.path.clone());
    }

    /// The run from the anchor to `index`, in place of what was picked. With no anchor, the
    /// chip alone, which becomes the anchor.
    pub(crate) fn extend(&mut self, items: &[Item], index: usize) {
        let Some(item) = items.get(index) else {
            return;
        };
        let from = (self.anchor.as_ref())
            .and_then(|anchor| items.iter().position(|i| same_path(&i.path, anchor)));
        let Some(from) = from else {
            self.picked = vec![item.path.clone()];
            self.anchor = Some(item.path.clone());
            return;
        };
        let run = &items[from.min(index)..=from.max(index)];
        self.picked = run.iter().map(|i| i.path.clone()).collect();
    }

    /// Forget what is no longer among `items`.
    pub(crate) fn keep(&mut self, items: &[Item]) {
        let parked = |p: &Path| items.iter().any(|i| same_path(&i.path, p));
        self.picked.retain(|p| parked(p));
        if self.anchor.as_deref().is_some_and(|a| !parked(a)) {
            self.anchor = None;
        }
    }

    pub(crate) fn rename(&mut self, from: &Path, to: &Path) {
        for path in self.picked.iter_mut().chain(self.anchor.as_mut()) {
            if same_path(path, from) {
                *path = to.to_path_buf();
            }
        }
    }
}

/// The folder all of `paths` sit in, if they share one (a new folder for them goes there).
pub fn common_parent(paths: &[PathBuf]) -> Option<PathBuf> {
    let parent = paths.first()?.parent()?;
    (paths.iter())
        .all(|p| p.parent().is_some_and(|other| same_path(other, parent)))
        .then(|| parent.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledge::Ledge;

    fn ledge(names: &[&str]) -> Ledge {
        let mut ledge = Ledge::default();
        ledge.add(names.iter().map(|n| PathBuf::from(format!(r"C:\x\{n}"))));
        ledge
    }

    fn picked(ledge: &Ledge) -> Vec<String> {
        (ledge.items().iter())
            .filter(|i| ledge.selection().contains(&i.path))
            .map(|i| i.name())
            .collect()
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "Windows paths")]
    fn ctrl_click_picks_and_puts_back() {
        let mut ledge = ledge(&["a", "b", "c"]);
        ledge.toggle_selected(0);
        ledge.toggle_selected(2);
        assert_eq!(picked(&ledge), ["a", "c"]);
        ledge.toggle_selected(0);
        assert_eq!(picked(&ledge), ["c"]);
        ledge.toggle_selected(9);
        assert_eq!(picked(&ledge), ["c"]);
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "Windows paths")]
    fn shift_click_picks_the_run_from_the_anchor_either_way() {
        let mut ledge = ledge(&["a", "b", "c", "d", "e"]);
        ledge.toggle_selected(2);
        ledge.select_through(4);
        assert_eq!(picked(&ledge), ["c", "d", "e"]);
        // The anchor stays put: a second Shift-click replaces the run.
        ledge.select_through(0);
        assert_eq!(picked(&ledge), ["a", "b", "c"]);
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "Windows paths")]
    fn shift_click_with_no_anchor_picks_the_chip_alone() {
        let mut ledge = ledge(&["a", "b", "c"]);
        ledge.select_through(1);
        assert_eq!(picked(&ledge), ["b"]);
        ledge.select_through(2);
        assert_eq!(picked(&ledge), ["b", "c"]);
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "Windows paths")]
    fn chips_that_leave_leave_the_selection() {
        let mut ledge = ledge(&["a", "b", "c"]);
        ledge.toggle_selected(0);
        ledge.toggle_selected(1);
        ledge.remove(1);
        assert_eq!(picked(&ledge), ["a"]);
        ledge.remove_path(Path::new(r"C:\X\A"));
        assert!(ledge.selection().is_empty());

        // The anchor went with them, and the file coming back does not bring it back: the ledge is
        // now c, a, and a Shift-click with no anchor picks the chip alone.
        ledge.add([PathBuf::from(r"C:\x\a")]);
        assert!(ledge.selection().is_empty());
        ledge.select_through(0);
        assert_eq!(picked(&ledge), ["c"]);

        ledge.prune(|_| false);
        assert!(ledge.selection().is_empty());
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "Windows paths")]
    fn clearing_the_ledge_or_the_selection_forgets_it() {
        let mut ledge = ledge(&["a", "b"]);
        ledge.toggle_selected(1);
        ledge.deselect();
        assert!(ledge.selection().is_empty());
        // The anchor is gone too.
        ledge.select_through(0);
        assert_eq!(picked(&ledge), ["a"]);
        ledge.clear();
        ledge.add([PathBuf::from(r"C:\x\a")]);
        assert!(ledge.selection().is_empty());
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "Windows paths")]
    fn a_renamed_file_stays_picked() {
        let mut ledge = ledge(&["a", "b"]);
        ledge.toggle_selected(0);
        ledge.rename(Path::new(r"C:\x\a"), PathBuf::from(r"C:\x\z"));
        assert_eq!(picked(&ledge), ["z"]);
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "Windows paths")]
    fn actions_take_the_selection_when_the_chip_is_in_it() {
        let mut ledge = ledge(&["a", "b", "c"]);
        let names = |items: Vec<Item>| items.iter().map(Item::name).collect::<Vec<_>>();
        assert_eq!(names(ledge.targets(1)), ["b"]);
        ledge.toggle_selected(2);
        ledge.toggle_selected(0);
        // In ledge order, whichever chip was clicked.
        assert_eq!(names(ledge.targets(2)), ["a", "c"]);
        // A chip outside the selection is acted on alone.
        assert_eq!(names(ledge.targets(1)), ["b"]);
        assert!(ledge.targets(9).is_empty());
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "Windows paths")]
    fn a_common_parent_is_one_folder_for_all() {
        let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(
            common_parent(&paths(&[r"C:\x\a.txt", r"c:\X\b"])),
            Some(PathBuf::from(r"C:\x"))
        );
        assert_eq!(common_parent(&paths(&[r"C:\x\a.txt", r"C:\y\b"])), None);
        assert_eq!(common_parent(&paths(&[r"C:\"])), None);
        assert_eq!(common_parent(&[]), None);
    }
}
