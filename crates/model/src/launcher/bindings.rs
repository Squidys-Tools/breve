//! What the user gave a launcher entry of their own: an alias to find it by, and a global shortcut
//! that opens it. An alias or a shortcut belongs to one entry at a time.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::hotkey::Hotkey;

const LONGEST_ALIAS: usize = 24;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Binding {
    /// The entry's name when it was given, for when the entry isn't in the list any more.
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    alias: Option<String>,
    /// As [`Hotkey`] writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shortcut: Option<String>,
}

/// By entry id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bindings(BTreeMap<String, Binding>);

/// A shortcut, and the entry it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    pub id: String,
    pub name: String,
    pub hotkey: Hotkey,
}

/// How a search matches an alias.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Match {
    Whole,
    Start,
}

/// `typed` as an alias is kept and searched: lowercase, one space between words. Empty for none.
pub fn alias_of(typed: &str) -> String {
    let words: Vec<&str> = typed.split_whitespace().collect();
    (words.join(" ").to_lowercase().chars())
        .filter(|c| !c.is_control())
        .take(LONGEST_ALIAS)
        .collect()
}

impl Bindings {
    pub fn alias(&self, id: &str) -> Option<&str> {
        self.0.get(id)?.alias.as_deref()
    }

    pub fn shortcut(&self, id: &str) -> Option<Hotkey> {
        Hotkey::parse(self.0.get(id)?.shortcut.as_deref()?)
    }

    /// Give the entry `alias`, taking it from the one that has it. An empty one takes away its own.
    pub fn set_alias(&mut self, id: &str, name: &str, alias: &str) {
        let alias = Some(alias_of(alias)).filter(|alias| !alias.is_empty());
        self.change(id, name, alias, |binding| &mut binding.alias);
    }

    /// Give the entry `hotkey`, taking it from the one that has it. None takes away its own.
    pub fn set_shortcut(&mut self, id: &str, name: &str, hotkey: Option<Hotkey>) {
        let shortcut = hotkey.map(|hotkey| hotkey.to_string());
        self.change(id, name, shortcut, |binding| &mut binding.shortcut);
    }

    fn change(
        &mut self,
        id: &str,
        name: &str,
        value: Option<String>,
        of: fn(&mut Binding) -> &mut Option<String>,
    ) {
        for binding in self.0.values_mut() {
            if value.is_some() && *of(binding) == value {
                *of(binding) = None;
            }
        }
        let binding = self.0.entry(id.to_owned()).or_default();
        name.clone_into(&mut binding.name);
        *of(binding) = value;
        self.tidy();
    }

    /// Take `hotkey` from the entry that has it.
    pub fn free(&mut self, hotkey: Hotkey) {
        for bound in self.shortcuts() {
            if bound.hotkey == hotkey {
                self.set_shortcut(&bound.id, &bound.name, None);
            }
        }
    }

    fn tidy(&mut self) {
        self.0
            .retain(|_, binding| binding.alias.is_some() || binding.shortcut.is_some());
    }

    /// The name of the entry other than `id` that has this alias.
    pub fn alias_holder(&self, id: &str, alias: &str) -> Option<&str> {
        let alias = alias_of(alias);
        self.holder(id, |_, binding| binding.alias.as_ref() == Some(&alias))
    }

    /// The name of the entry other than `id` that `hotkey` opens.
    pub fn shortcut_holder(&self, id: &str, hotkey: Hotkey) -> Option<&str> {
        self.holder(id, |other, _| self.shortcut(other) == Some(hotkey))
    }

    fn holder(&self, id: &str, has: impl Fn(&str, &Binding) -> bool) -> Option<&str> {
        (self.0.iter())
            .find(|(other, binding)| *other != id && has(other, binding))
            .map(|(_, binding)| binding.name.as_str())
    }

    /// Every shortcut, by entry id.
    pub fn shortcuts(&self) -> Vec<Bound> {
        (self.0.iter())
            .filter_map(|(id, binding)| {
                Some(Bound {
                    id: id.clone(),
                    name: binding.name.clone(),
                    hotkey: self.shortcut(id)?,
                })
            })
            .collect()
    }

    /// How `query`, already an [`alias_of`], finds the entry by its alias.
    pub(crate) fn find(&self, id: &str, query: &str) -> Option<Match> {
        let alias = self.alias(id)?;
        if query.is_empty() || !alias.starts_with(query) {
            return None;
        }
        Some(match alias.len() == query.len() {
            true => Match::Whole,
            false => Match::Start,
        })
    }

    /// Whether `query` is an entry's whole alias.
    pub fn is_alias(&self, query: &str) -> bool {
        let query = alias_of(query);
        self.0
            .values()
            .any(|binding| binding.alias.as_ref() == Some(&query))
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Bindings {
        serde_json::from_str(text).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(text: &str) -> Hotkey {
        Hotkey::parse(text).unwrap()
    }

    #[test]
    fn an_alias_is_kept_lowercase_with_single_spaces_and_short() {
        assert_eq!(alias_of("  Git   Hub "), "git hub");
        assert_eq!(alias_of(" \t"), "");
        assert_eq!(alias_of(&"é".repeat(40)).chars().count(), LONGEST_ALIAS);
    }

    #[test]
    fn an_alias_or_a_shortcut_moves_to_the_entry_it_is_given_to_last() {
        let mut bindings = Bindings::default();
        bindings.set_alias("firefox", "Firefox", "F");
        bindings.set_shortcut("firefox", "Firefox", Some(keys("Ctrl+Alt+F")));
        assert_eq!(bindings.alias_holder("files", " f "), Some("Firefox"));
        assert_eq!(bindings.alias_holder("firefox", "f"), None);
        assert_eq!(
            bindings.shortcut_holder("files", keys("Ctrl+Alt+F")),
            Some("Firefox")
        );
        assert_eq!(
            bindings.shortcut_holder("firefox", keys("Ctrl+Alt+F")),
            None
        );

        bindings.set_alias("files", "Files", "f");
        assert_eq!(bindings.alias("files"), Some("f"));
        assert_eq!(bindings.alias("firefox"), None);
        assert_eq!(bindings.shortcut("firefox"), Some(keys("Ctrl+Alt+F")));
        bindings.set_shortcut("files", "Files", Some(keys("Ctrl+Alt+F")));
        let shortcuts = bindings.shortcuts();
        assert_eq!(shortcuts.len(), 1);
        assert_eq!(shortcuts[0].name, "Files");
        bindings.free(keys("Ctrl+Alt+F"));
        assert_eq!(bindings.shortcuts(), []);
    }

    #[test]
    fn taking_both_away_leaves_nothing() {
        let mut bindings = Bindings::default();
        bindings.set_alias("files", "Files", "f");
        bindings.set_shortcut("files", "Files", Some(keys("Alt+E")));
        bindings.set_alias("files", "Files", " ");
        assert_eq!(bindings.alias("files"), None);
        assert_eq!(bindings.shortcut("files"), Some(keys("Alt+E")));
        bindings.set_shortcut("files", "Files", None);
        assert_eq!(bindings, Bindings::default());
    }

    #[test]
    fn a_search_finds_the_start_of_an_alias_and_nothing_inside_it() {
        let mut bindings = Bindings::default();
        bindings.set_alias("github", "GitHub", "gh");
        assert_eq!(bindings.find("github", "gh"), Some(Match::Whole));
        assert_eq!(bindings.find("github", "g"), Some(Match::Start));
        assert_eq!(bindings.find("github", "h"), None);
        assert_eq!(bindings.find("github", ""), None);
        assert_eq!(bindings.find("other", "gh"), None);
        assert!(bindings.is_alias(" GH"));
        assert!(!bindings.is_alias("g"));
        assert!(!bindings.is_alias(""));
    }

    #[test]
    fn json_round_trips_and_a_bad_shortcut_loses_only_itself() {
        let mut bindings = Bindings::default();
        bindings.set_alias("github", "GitHub", "gh");
        bindings.set_shortcut("files", "Files", Some(keys("Win+Shift+E")));
        assert_eq!(Bindings::from_json(&bindings.to_json()), bindings);
        assert_eq!(Bindings::from_json("not json"), Bindings::default());
        let odd = r#"{"a":{"name":"A","alias":"a","shortcut":"Hyper+Q"},"b":{"name":"B","shortcut":"Alt+B"}}"#;
        let odd = Bindings::from_json(odd);
        assert_eq!(odd.alias("a"), Some("a"));
        assert_eq!(odd.shortcut("a"), None);
        assert_eq!(odd.shortcuts().len(), 1);
    }
}
