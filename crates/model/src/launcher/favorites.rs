//! The launcher's pinned entry ids and their order.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

/// Entry ids the user pinned, in the order the launcher shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Favorites(Vec<String>);

impl Favorites {
    pub fn contains(&self, id: &str) -> bool {
        self.0.iter().any(|favorite| favorite == id)
    }

    pub fn add(&mut self, id: &str) {
        if !self.contains(id) {
            self.0.push(id.into());
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let Some(position) = self.0.iter().position(|favorite| favorite == id) else {
            return false;
        };
        self.0.remove(position);
        true
    }

    pub fn toggle(&mut self, id: &str) -> bool {
        if self.remove(id) {
            return false;
        }
        self.add(id);
        true
    }

    pub fn move_by(&mut self, id: &str, delta: isize) {
        let Some(position) = self.0.iter().position(|favorite| favorite == id) else {
            return;
        };
        let last = self.0.len() - 1;
        let target = (position as isize)
            .saturating_add(delta)
            .clamp(0, last as isize) as usize;
        let id = self.0.remove(position);
        self.0.insert(target, id);
    }

    pub fn ids(&self) -> &[String] {
        &self.0
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Favorites {
        let mut favorites: Favorites = serde_json::from_str(text).unwrap_or_default();
        let mut seen = HashSet::new();
        favorites.0.retain(|id| seen.insert(id.clone()));
        favorites
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_remove_and_toggle_leave_no_trace() {
        let mut favorites = Favorites::default();
        favorites.add("one");
        favorites.add("two");
        favorites.add("one");
        assert_eq!(favorites.ids(), ["one", "two"]);
        assert!(favorites.contains("one"));
        assert!(!favorites.contains("three"));
        assert!(favorites.remove("one"));
        assert!(!favorites.remove("one"));
        assert_eq!(favorites.ids(), ["two"]);
        assert!(favorites.toggle("one"));
        assert_eq!(favorites.ids(), ["two", "one"]);
        assert!(!favorites.toggle("one"));
        assert_eq!(favorites.ids(), ["two"]);
        favorites.remove("two");
        assert_eq!(favorites, Favorites::default());
    }

    #[test]
    fn move_by_reorders_and_clamps_at_the_ends() {
        let mut favorites = Favorites::default();
        for id in ["one", "two", "three", "four"] {
            favorites.add(id);
        }
        favorites.move_by("one", 2);
        assert_eq!(favorites.ids(), ["two", "three", "one", "four"]);
        favorites.move_by("four", -3);
        assert_eq!(favorites.ids(), ["four", "two", "three", "one"]);
        favorites.move_by("two", -99);
        assert_eq!(favorites.ids(), ["two", "four", "three", "one"]);
        favorites.move_by("three", 99);
        assert_eq!(favorites.ids(), ["two", "four", "one", "three"]);
        favorites.move_by("missing", 1);
        assert_eq!(favorites.ids(), ["two", "four", "one", "three"]);
    }

    #[test]
    fn order_survives_json_and_bad_json_is_empty() {
        let mut favorites = Favorites::default();
        for id in ["zeta", "alpha", "middle"] {
            favorites.add(id);
        }
        assert_eq!(Favorites::from_json(&favorites.to_json()), favorites);
        assert_eq!(Favorites::from_json("not json"), Favorites::default());
        assert_eq!(
            Favorites::from_json(r#"{"unexpected":[]}"#),
            Favorites::default()
        );
    }

    #[test]
    fn duplicates_in_json_keep_their_first_place_only() {
        let favorites = Favorites::from_json(r#"["one","two","one","three","two"]"#);
        assert_eq!(favorites.ids(), ["one", "two", "three"]);
    }
}
