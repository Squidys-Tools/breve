//! The launcher index's on-disk form and the change check that decides when to swap it.

use super::{Entry, Kind};

pub fn index_to_json(entries: &[Entry]) -> String {
    serde_json::to_string(entries).unwrap_or_default()
}

pub fn index_from_json(text: &str) -> Vec<Entry> {
    serde_json::from_str(text).unwrap_or_default()
}

/// Order-insensitive equality by everything that defines a launchable entry.
pub fn same(a: &[Entry], b: &[Entry]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    ordered(a) == ordered(b)
}

fn ordered(entries: &[Entry]) -> Vec<&Entry> {
    let mut ordered: Vec<&Entry> = entries.iter().collect();
    ordered.sort_by(|a, b| {
        a.id.cmp(&b.id)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| kind_rank(a.kind).cmp(&kind_rank(b.kind)))
            .then_with(|| a.path.cmp(&b.path))
    });
    ordered
}

fn kind_rank(kind: Kind) -> u8 {
    match kind {
        Kind::App => 0,
        Kind::Command => 1,
        Kind::Page => 2,
        Kind::File => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn entries() -> Vec<Entry> {
        vec![
            Entry {
                id: "app.notepad".into(),
                name: "Notepad".into(),
                kind: Kind::App,
                path: Some(PathBuf::from(r"C:\Windows\notepad.exe")),
                quick: Vec::new(),
            },
            Entry {
                id: "breve:settings".into(),
                name: "Open settings".into(),
                kind: Kind::Command,
                path: None,
                quick: Vec::new(),
            },
        ]
    }

    #[test]
    fn an_index_round_trips_through_json() {
        let entries = entries();
        assert_eq!(index_from_json(&index_to_json(&entries)), entries);
        assert!(index_from_json("not json").is_empty());
        assert!(index_from_json(r#"{"not":"a list"}"#).is_empty());
    }

    #[test]
    fn same_ignores_order_but_not_content() {
        let entries = entries();
        let mut reversed = entries.clone();
        reversed.reverse();
        assert!(same(&entries, &reversed));

        let mut renamed = entries.clone();
        renamed[0].name = "Notepad++".into();
        assert!(!same(&entries, &renamed));

        let mut pathed = entries.clone();
        pathed[0].path = None;
        assert!(!same(&entries, &pathed));

        let shorter = entries[..1].to_vec();
        assert!(!same(&entries, &shorter));
    }

    #[test]
    fn duplicate_entries_count_for_same() {
        let all = entries();
        let entry = all[0].clone();
        let a = vec![entry.clone(), entry.clone()];
        let b = vec![entry];
        assert!(same(&a, &a));
        assert!(!same(&a, &b));
    }
}
