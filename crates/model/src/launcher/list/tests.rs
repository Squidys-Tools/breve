use super::*;

const NOW: u64 = 1_800_000_000;

fn entry(id: &str, name: &str, kind: Kind) -> Entry {
    Entry {
        id: id.into(),
        name: name.into(),
        kind,
        path: None,
        quick: Vec::new(),
    }
}

fn app(id: &str, name: &str) -> Entry {
    entry(id, name, Kind::App)
}

fn command(id: &str, name: &str) -> Entry {
    entry(id, name, Kind::Command)
}

fn rows(
    entries: &[Entry],
    query: &str,
    favorites: &Favorites,
    frecency: &Frecency,
    limit: usize,
) -> Vec<(Section, String)> {
    listed(entries, query, favorites, frecency, NOW, limit)
        .into_iter()
        .map(|row| (row.section, entries[row.index].id.clone()))
        .collect()
}

#[test]
fn section_labels_are_the_list_headings() {
    assert_eq!(section_label(Section::Favorites), "Favorites");
    assert_eq!(section_label(Section::Applications), "Applications");
    assert_eq!(section_label(Section::Commands), "Commands");
    assert_eq!(section_label(Section::Results), "Results");
}

#[test]
fn an_empty_query_lists_favorites_apps_then_commands() {
    let entries = vec![
        app("app-z", "Zeta"),
        command("cmd-z", "Zed"),
        app("app-a", "Alpha"),
        command("cmd-a", "Aardvark"),
        app("app-v", "Visual Studio Code"),
        app("app-n", "Notepad"),
        entry("page-e", "Emojis", Kind::Page),
    ];
    let mut favorites = Favorites::default();
    favorites.add("app-v");
    favorites.add("cmd-z");
    favorites.add("missing");
    let got = rows(&entries, "  ", &favorites, &Frecency::default(), 50);
    assert_eq!(
        got,
        vec![
            (Section::Favorites, "app-v".into()),
            (Section::Favorites, "cmd-z".into()),
            (Section::Applications, "app-a".into()),
            (Section::Applications, "app-n".into()),
            (Section::Applications, "app-z".into()),
            (Section::Commands, "cmd-a".into()),
            (Section::Commands, "page-e".into()),
        ]
    );
}

#[test]
fn applications_sort_case_insensitively_and_tie_by_id() {
    let entries = vec![
        entry("b", "notepad", Kind::App),
        entry("a", "Notepad", Kind::App),
        app("c", "Calculator"),
    ];
    let got = rows(
        &entries,
        "",
        &Favorites::default(),
        &Frecency::default(),
        50,
    );
    assert_eq!(
        got,
        vec![
            (Section::Applications, "c".into()),
            (Section::Applications, "a".into()),
            (Section::Applications, "b".into()),
        ]
    );
}

#[test]
fn a_frequently_launched_entry_beats_an_unused_equal_match() {
    let entries = vec![app("cold", "Notes"), app("warm", "Notes")];
    let mut frecency = Frecency::default();
    for _ in 0..10 {
        frecency.record("warm", NOW);
    }
    let got = rows(&entries, "notes", &Favorites::default(), &frecency, 50);
    assert_eq!(
        got,
        vec![
            (Section::Results, "warm".into()),
            (Section::Results, "cold".into()),
        ]
    );
}

#[test]
fn frecency_outranks_a_better_match_from_the_start_of_a_word() {
    let entries = vec![
        app("settings", "Settings"),
        app("spotify", "Spotify"),
        app("vsc", "Visual Studio Code"),
    ];
    let mut frecency = Frecency::default();
    frecency.record("vsc", NOW);
    frecency.record("vsc", NOW);
    frecency.record("spotify", NOW);
    let got = rows(&entries, "s", &Favorites::default(), &frecency, 9);
    let ids: Vec<&str> = got.iter().map(|(_, id)| id.as_str()).collect();
    assert_eq!(ids, ["vsc", "spotify", "settings"]);
}

#[test]
fn a_favorite_leads_the_unused_and_yields_to_what_is_used_more() {
    let entries = vec![app("short", "Alpha!"), app("long", "Alpha!!")];
    let mut favorites = Favorites::default();
    favorites.add("long");
    let got = rows(&entries, "alpha", &favorites, &Frecency::default(), 9);
    assert_eq!(got[0].1, "long");

    let mut frecency = Frecency::default();
    frecency.record("short", NOW);
    frecency.record("short", NOW);
    let got = rows(&entries, "alpha", &favorites, &frecency, 9);
    assert_eq!(got[0].1, "short");
}

#[test]
fn use_cannot_lift_a_match_out_of_its_band() {
    let entries = vec![
        app("exact", "Ode"),
        app("prefix", "Odeon"),
        app("inside", "Code"),
        app("scattered", "Outside"),
    ];
    let mut frecency = Frecency::default();
    for id in ["scattered", "inside", "prefix"] {
        for _ in 0..if id == "scattered" { 30 } else { 10 } {
            frecency.record(id, NOW);
        }
    }
    let got = rows(&entries, "ode", &Favorites::default(), &frecency, 9);
    let ids: Vec<&str> = got.iter().map(|(_, id)| id.as_str()).collect();
    assert_eq!(ids, ["exact", "prefix", "inside", "scattered"]);
}

#[test]
fn an_empty_query_lists_what_is_used_most_under_the_favorites() {
    let entries: Vec<Entry> = ["a", "b", "c", "d", "e", "f", "g"]
        .map(|id| app(id, id))
        .into();
    let mut frecency = Frecency::default();
    for (times, id) in ["a", "b", "c", "d", "e", "f"].into_iter().enumerate() {
        for _ in 0..=times {
            frecency.record(id, NOW);
        }
    }
    for _ in 0..20 {
        frecency.record("uninstalled", NOW);
    }
    let mut favorites = Favorites::default();
    favorites.add("f");
    let got = rows(&entries, "", &favorites, &frecency, 50);
    let listed: Vec<(Section, &str)> = got.iter().map(|(s, id)| (*s, id.as_str())).collect();
    assert_eq!(
        listed,
        [
            (Section::Favorites, "f"),
            (Section::Frequent, "e"),
            (Section::Frequent, "d"),
            (Section::Frequent, "c"),
            (Section::Frequent, "b"),
            (Section::Frequent, "a"),
            (Section::Applications, "g"),
        ]
    );
    assert_eq!(rows(&entries, "", &favorites, &frecency, 3).len(), 3);
}

#[test]
fn initials_put_visual_studio_code_first() {
    let entries = vec![
        app("vs2022", "Visual Studio 2022"),
        app("steam", "Steam"),
        app("spotify", "Spotify"),
        app("settings", "Settings"),
        app("snipping", "Snipping Tool"),
        app("powershell", "PowerShell"),
        app("ise", "Windows PowerShell ISE"),
        app("notepad", "Notepad"),
        app("notepad++", "Notepad++"),
        app("cmd", "Command Prompt"),
        app("calculator", "Calculator"),
        app("vsc", "Visual Studio Code"),
    ];
    let got = rows(
        &entries,
        "vsc",
        &Favorites::default(),
        &Frecency::default(),
        50,
    );
    assert_eq!(got[0], (Section::Results, "vsc".into()));
}

#[test]
fn an_alias_puts_its_entry_above_every_name_and_its_start_among_them() {
    let entries = vec![
        app("g", "G"),
        app("gimp", "Gimp"),
        command("clipboard", "Clipboard History"),
    ];
    let mut bindings = Bindings::default();
    bindings.set_alias("clipboard", "Clipboard History", "gi");
    let got = |query: &str| -> Vec<String> {
        let (favorites, frecency) = (Favorites::default(), Frecency::default());
        (Prepared::new(&entries).listed(query, &favorites, &frecency, &bindings, NOW, 9))
            .iter()
            .map(|row| entries[row.index].id.clone())
            .collect()
    };
    assert_eq!(got("GI"), ["clipboard", "gimp"]);
    assert_eq!(got("g"), ["g", "gimp", "clipboard"]);
    assert_eq!(got("gim"), ["gimp"]);
    assert_eq!(got("history"), ["clipboard"]);
}

#[test]
fn results_are_limited_and_deterministic() {
    let entries = vec![
        app("b", "Alpha"),
        app("a", "Alpha"),
        app("c", "Alphabet"),
        app("d", "Alphabetical"),
    ];
    let frecency = Frecency::default();
    let favorites = Favorites::default();
    let got = rows(&entries, "alpha", &favorites, &frecency, 2);
    assert_eq!(got.len(), 2);
    let all = rows(&entries, "alpha", &favorites, &frecency, 50);
    let again = rows(&entries, "alpha", &favorites, &frecency, 50);
    assert_eq!(all, again);
}

#[test]
fn prepared_and_one_shot_listing_agree() {
    let entries = vec![
        app("vsc", "Visual Studio Code"),
        app("note", "Notepad"),
        command("settings", "Open settings"),
    ];
    let favorites = Favorites::default();
    let frecency = Frecency::default();
    for query in ["", "vsc", "note"] {
        assert_eq!(
            listed(&entries, query, &favorites, &frecency, NOW, 20),
            Prepared::new(&entries).listed(
                query,
                &favorites,
                &frecency,
                &Bindings::default(),
                NOW,
                20
            )
        );
    }
}
