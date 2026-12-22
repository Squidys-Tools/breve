//! Cleaner's rules, after Droppy's: places that hold only what an app can make again (temporary
//! files, caches), found and measured by the OS layer, kept or left out a category at a time, and
//! moved to the trash together. What counts as a place, and how it is trashed, is the OS's; this
//! decides what is worth showing, what a selection holds, and what must never be touched.

use std::path::{Component, Path, PathBuf};

mod targets;

pub use targets::{Roots, System, Target, targets};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Temp,
    Caches,
    Browsers,
    Developer,
}

impl Category {
    pub const ALL: [Category; 4] = [
        Category::Temp,
        Category::Caches,
        Category::Browsers,
        Category::Developer,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Temp => "Temporary files",
            Category::Caches => "App caches",
            Category::Browsers => "Browser caches",
            Category::Developer => "Developer caches",
        }
    }

    fn at(self) -> usize {
        match self {
            Category::Temp => 0,
            Category::Caches => 1,
            Category::Browsers => 2,
            Category::Developer => 3,
        }
    }
}

/// A place to clean and how much is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub category: Category,
    pub path: PathBuf,
    pub bytes: u64,
}

/// Fewest named folders a path may have to be moved: never a drive, a home folder or a top-level
/// folder, whatever a bug or a symlink in the scan says.
const LEAST_DEPTH: usize = 4;

/// Whether `path` may be trashed: absolute, going nowhere through `..`, and at least
/// [`LEAST_DEPTH`] folders down.
pub fn removable(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let mut depth = 0;
    for part in path.components() {
        match part {
            Component::ParentDir | Component::CurDir => return false,
            Component::Normal(_) => depth += 1,
            Component::Prefix(_) | Component::RootDir => {}
        }
    }
    depth >= LEAST_DEPTH
}

/// What a scan found, and which categories are to be cleaned.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    found: Vec<Found>,
    chosen: [bool; 4],
}

impl Report {
    /// Empty places and places that may not be touched are left out; every category with
    /// something in it starts chosen.
    pub fn new(found: Vec<Found>) -> Self {
        let found: Vec<Found> = (found.into_iter())
            .filter(|place| place.bytes > 0 && removable(&place.path))
            .collect();
        let mut chosen = [false; 4];
        for place in &found {
            chosen[place.category.at()] = true;
        }
        Report { found, chosen }
    }

    /// The categories with something in them, in their usual order.
    pub fn categories(&self) -> Vec<Category> {
        (Category::ALL.into_iter())
            .filter(|category| self.bytes(*category) > 0)
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }

    /// What `category` holds.
    pub fn bytes(&self, category: Category) -> u64 {
        (self.found.iter())
            .filter(|place| place.category == category)
            .map(|place| place.bytes)
            .sum()
    }

    pub fn is_chosen(&self, category: Category) -> bool {
        self.chosen[category.at()]
    }

    pub fn toggle(&mut self, category: Category) {
        let chosen = &mut self.chosen[category.at()];
        *chosen = !*chosen;
    }

    /// What the chosen categories hold.
    pub fn chosen_bytes(&self) -> u64 {
        (self.found.iter())
            .filter(|place| self.is_chosen(place.category))
            .map(|place| place.bytes)
            .sum()
    }

    /// The places in the chosen categories.
    pub fn chosen_places(&self) -> Vec<Found> {
        (self.found.iter())
            .filter(|place| self.is_chosen(place.category))
            .cloned()
            .collect()
    }
}

/// A running scan's line: how many files and folders it has looked at, and what they hold.
pub fn progress(entries: u64, bytes: u64) -> String {
    let size = crate::transform::size(bytes);
    match entries {
        0 => "Nothing is moved yet".to_owned(),
        1 => format!("1 item, {size} so far"),
        entries => format!("{} items, {size} so far", grouped(entries)),
    }
}

/// `number` with a comma between each group of three digits.
pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// How a clean-up went: what left, and how many places refused (a file in use, a trash that
/// can't be reached).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub freed: u64,
    pub failed: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An absolute path on either platform's terms.
    fn at(rest: &str) -> String {
        if cfg!(windows) {
            format!("C:/{rest}")
        } else {
            format!("/{rest}")
        }
    }

    fn place(category: Category, rest: &str, bytes: u64) -> Found {
        Found {
            category,
            path: PathBuf::from(at(rest)),
            bytes,
        }
    }

    #[test]
    fn only_deep_clean_paths_are_removable() {
        let removable = |rest: &str| removable(Path::new(&at(rest)));
        assert!(removable("home/ana/.cache/pip"));
        assert!(!removable("home/ana/.cache"));
        assert!(!removable("home/ana"));
        assert!(!removable(""));
        assert!(!removable("home/ana/.cache/../.ssh/keys"));
        assert!(!super::removable(Path::new("relative/a/b/c/d")));
    }

    #[test]
    fn a_report_drops_the_empty_and_the_forbidden_and_starts_with_everything_chosen() {
        let report = Report::new(vec![
            place(Category::Caches, "home/ana/.cache/mesa", 700),
            place(Category::Caches, "home/ana/.cache/fonts", 300),
            place(Category::Browsers, "home/ana/.cache/chrome", 0),
            place(Category::Developer, "home/ana", 9_000),
        ]);
        assert_eq!(report.categories(), [Category::Caches]);
        assert_eq!(report.bytes(Category::Caches), 1_000);
        assert!(report.is_chosen(Category::Caches));
        assert!(!report.is_chosen(Category::Browsers));
        assert_eq!(report.chosen_bytes(), 1_000);
    }

    #[test]
    fn a_running_scan_counts_what_it_has_looked_at() {
        assert_eq!(progress(0, 0), "Nothing is moved yet");
        assert_eq!(progress(1, 300), "1 item, 300 bytes so far");
        assert_eq!(progress(999, 4_000), "999 items, 4 KB so far");
        assert_eq!(
            progress(1_234_567, 2_500_000_000),
            "1,234,567 items, 2.5 GB so far"
        );
    }

    #[test]
    fn toggling_a_category_changes_what_is_moved() {
        let mut report = Report::new(vec![
            place(Category::Caches, "home/ana/.cache/mesa", 700),
            place(Category::Developer, "home/ana/.cache/pip", 5_000),
        ]);
        report.toggle(Category::Developer);
        assert_eq!(report.chosen_bytes(), 700);
        let paths: Vec<_> = (report.chosen_places().into_iter())
            .map(|place| place.path)
            .collect();
        assert_eq!(paths, [PathBuf::from(at("home/ana/.cache/mesa"))]);
        report.toggle(Category::Developer);
        assert_eq!(report.chosen_bytes(), 5_700);
    }
}
