use super::*;
use crate::fold::Folded;
use crate::tree::{NO_PARENT, Tree};

const NOW: u32 = 1_800_000_000;
const DAY: u32 = 24 * 60 * 60;

fn index(files: &[(&str, &[&str])]) -> Index {
    let mut tree = Tree::default();
    let root = tree.folder(NO_PARENT, b"/home/me", 1, 0);
    for (path, names) in files {
        let mut folder = root;
        for part in path.split('/').filter(|part| !part.is_empty()) {
            folder = (tree.folders.iter())
                .position(|found| {
                    found.parent == folder && tree.text(found.name) == part.as_bytes()
                })
                .map_or_else(
                    || tree.folder(folder, part.as_bytes(), 1, 0),
                    |at| at as u32,
                );
        }
        for name in *names {
            tree.file(folder, name.as_bytes(), NOW - 400 * DAY);
        }
    }
    Index::build(tree, NOW, b"").unwrap()
}

fn found(index: &Index, query: &str) -> Vec<String> {
    (index.search(&Query::new(query), 20).into_iter())
        .map(|entry| String::from_utf8(index.path(entry, b'/')).unwrap())
        .map(|path| path.trim_start_matches("/home/me/").to_owned())
        .collect()
}

#[test]
fn names_starting_with_the_query_come_before_those_with_it_inside() {
    let index = index(&[(
        "docs",
        &[
            "misreported.txt",
            "Annual Report.txt",
            "report.txt",
            "reporting.txt",
        ],
    )]);
    assert_eq!(
        found(&index, "report"),
        [
            "docs/report.txt",
            "docs/reporting.txt",
            "docs/Annual Report.txt",
            "docs/misreported.txt"
        ]
    );
}

#[test]
fn a_name_and_its_extension_may_have_more_between_them() {
    let names = [
        "x-ray photo.png",
        "x-ray photo.png.bak",
        "ray notes.txt",
        "ray.png",
        "gray.png",
    ];
    let index = index(&[("scans", &names)]);
    assert_eq!(
        found(&index, "ray.png"),
        [
            "scans/ray.png",
            "scans/x-ray photo.png",
            "scans/x-ray photo.png.bak",
            "scans/gray.png"
        ]
    );
    assert_eq!(found(&index, "rya.png")[0], "scans/ray.png");
    assert_eq!(found(&index, "ray.txt"), ["scans/ray notes.txt"]);
}

#[test]
fn words_are_found_in_the_name_or_in_the_folders_above() {
    let index = index(&[
        ("Work/Acme", &["invoice 7.pdf", "logo.png"]),
        ("Work/Globex", &["invoice 8.pdf", "acme invoice.pdf"]),
    ]);
    let mut both = found(&index, "invoice acme");
    both.sort();
    assert_eq!(
        both,
        ["Work/Acme/invoice 7.pdf", "Work/Globex/acme invoice.pdf"]
    );
    assert_eq!(found(&index, "acme/invoice"), ["Work/Acme/invoice 7.pdf"]);
    assert_eq!(found(&index, "in:acme ext:png"), ["Work/Acme/logo.png"]);
    assert_eq!(
        found(&index, "invoice !acme"),
        ["Work/Globex/invoice 8.pdf"]
    );
    assert_eq!(found(&index, "folder:acme"), ["Work/Acme"]);
    assert_eq!(found(&index, "*.png"), ["Work/Acme/logo.png"]);
}

#[test]
fn initials_and_misspellings_are_found_when_little_else_is() {
    let index = index(&[(
        "",
        &["presentation.key", "Visual Studio Code.lnk", "other.txt"],
    )]);
    assert_eq!(found(&index, "presentaiton"), ["presentation.key"]);
    assert_eq!(found(&index, "vsc"), ["Visual Studio Code.lnk"]);
    assert!(found(&index, "zebra").is_empty());
}

#[test]
fn what_is_added_and_removed_since_is_searched_too() {
    let mut index = index(&[("Work/Acme", &["invoice.pdf"]), ("Work", &["notes.txt"])]);
    let acme = index.search(&Query::new("folder:acme"), 1)[0];
    let work = index.folder_of(acme);
    index.remove(acme);
    assert!(found(&index, "invoice").is_empty());
    let globex = index.add_folder(work, b"Globex", 1, 0);
    index.add_file(globex, b"invoice 9.pdf", NOW, NOW);
    for index in [index.clone(), Index::build(index.tree(), NOW, b"").unwrap()] {
        assert_eq!(found(&index, "invoice"), ["Work/Globex/invoice 9.pdf"]);
        assert_eq!(
            found(&index, "invoice globex"),
            ["Work/Globex/invoice 9.pdf"]
        );
        assert_eq!(found(&index, "globex/"), ["Work/Globex/invoice 9.pdf"]);
        assert_eq!(index.len(), 4);
    }
}

#[test]
fn a_number_is_not_taken_for_another() {
    let index = index(&[("photos", &["IMG_0042.jpg", "IMG_0043.jpg", "IMG_1042.jpg"])]);
    assert_eq!(found(&index, "img0042"), ["photos/IMG_0042.jpg"]);
    assert_eq!(found(&index, "imgg_0042"), ["photos/IMG_0042.jpg"]);
}

#[test]
fn every_name_with_few_enough_typos_is_found() {
    let words = ["receive", "house", "presentation", "blackboard"];
    // Each beside many that share its first letters, so its block is found by its runs alone.
    let others: Vec<String> = (0..200).map(|at| format!("rhpb{at}.txt")).collect();
    let mut names: Vec<&str> = others.iter().map(String::as_str).collect();
    names.extend(words);
    let index = index(&[("", &names)]);
    for word in words {
        let letters = word.as_bytes();
        for at in 1..letters.len() {
            let mut typos = vec![[&letters[..at], b"x", &letters[at..]].concat()];
            typos.push([&letters[..at], b"x", &letters[at + 1..]].concat());
            typos.push([&letters[..at], &letters[at + 1..]].concat());
            let mut swapped = letters.to_vec();
            swapped.swap(at, (at + 1).min(letters.len() - 1));
            typos.push(swapped);
            for typo in typos {
                let typo = String::from_utf8(typo).unwrap();
                if typo.len() >= 5 {
                    assert!(found(&index, &typo).contains(&word.to_owned()), "{typo}");
                }
            }
        }
    }
    assert_eq!(found(&index, "presetnatoin"), ["presentation"]);
}

/// The same numbers each run, spread well enough to pick names by.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % sides
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.roll(from.len())]
    }
}

const WORDS: [&str; 16] = [
    "tax",
    "Report",
    "acme",
    "photo",
    "img",
    "Main",
    "index",
    "2024",
    "42",
    "über",
    "a",
    "to",
    "Portal",
    "sport",
    "reporter",
    "mainframe",
];

fn name(dice: &mut Dice) -> String {
    let mut name = String::new();
    for _ in 0..=dice.roll(3) {
        name += dice.pick(&WORDS);
        name += dice.pick(&["", "-", " ", "_"]);
    }
    name + dice.pick(&["", ".pdf", ".rs", ".tar.gz", ".PNG"])
}

/// The costs of the best entries, worked out one entry at a time without any index.
fn slowly(index: &Index, query: &Query, limit: usize) -> Vec<u32> {
    let base = index.base();
    let words: Vec<&Word> = query
        .words
        .iter()
        .filter(|word| word.place == Where::NameOrPath)
        .collect();
    let cost_in = |word: &Word, name: &[u8]| {
        let folded = Folded::new(name);
        score::cost(word, &folded.text, |at| {
            folded.starts.contains(&(at as u32))
        })
    };
    let above = |word: &Word, folder: u32| {
        let mut at = folder;
        while at != NO_PARENT && word.text.len() > 1 {
            if cost_in(word, index.folder_name(at)).is_some_and(|cost| cost < score::INSIDE) {
                return true;
            }
            at = index.parent(at);
        }
        false
    };
    let mut costs = Vec::new();
    for entry in 0..(base.entries() + index.added.len()) as u32 {
        let added = (entry as usize)
            .checked_sub(base.entries())
            .map(|at| &index.added[at]);
        if added.is_some_and(|added| !index.is_there(added))
            || added.is_none() && index.is_gone(entry as usize)
        {
            continue;
        }
        let rank = added.map_or_else(|| base.rank[entry as usize], |added| added.rank);
        let (name, folder) = (index.name(entry), index.folder_of(entry));
        let fits = (query.words.iter())
            .all(|word| word.place != Where::Path || above(word, folder))
            && !query.without.iter().any(|word| above(word, folder))
            && query.admits(&Folded::new(name).text)
            && (query.extensions.is_empty() || !index.is_folder(entry));
        let in_name: Vec<Option<u32>> = words.iter().map(|word| cost_in(word, name)).collect();
        let named = words.is_empty() || in_name.iter().any(Option::is_some);
        let sum: Option<u32> = (words.iter().zip(&in_name))
            .map(|(word, cost)| {
                cost.or_else(|| (words.len() > 1 && above(word, folder)).then_some(score::IN_PATH))
            })
            .sum();
        if fits
            && named
            && let Some(sum) = sum
        {
            costs.push(sum / words.len().max(1) as u32 + u32::from(rank));
        }
    }
    costs.sort_unstable();
    costs.truncate(limit);
    costs
}

fn costs(index: &Index, query: &Query, limit: usize) -> Vec<u32> {
    let base = index.base();
    let found = Search::new(index, query).run(limit, true).into_sorted();
    assert!(found.iter().all(|&(_, entry)| {
        (entry as usize) >= base.entries() || !index.is_gone(entry as usize)
    }));
    found.into_iter().map(|(cost, _)| cost).collect()
}

#[test]
fn the_index_finds_what_reading_every_name_would() {
    let mut dice = Dice(7);
    let mut tree = Tree::default();
    tree.folder(NO_PARENT, b"/home/me", 1, 0);
    for _ in 0..60 {
        let parent = dice.roll(tree.folders.len()) as u32;
        let name = name(&mut dice);
        tree.folder(parent, name.as_bytes(), 1, 0);
    }
    for _ in 0..900 {
        let folder = dice.roll(tree.folders.len()) as u32;
        let name = name(&mut dice);
        tree.file(folder, name.as_bytes(), NOW - dice.roll(3_000) as u32 * DAY);
    }
    let mut index = Index::build(tree, NOW, b"").unwrap();
    let mut check = |index: &Index| {
        for _ in 0..250 {
            let mut typed = String::new();
            for _ in 0..=dice.roll(3) {
                typed += dice.pick(&["", "", "", "", "!", "in:", "ext:pdf ", "\""]);
                let word = dice.pick(&WORDS);
                let short = word.chars().take(1 + dice.roll(6)).collect::<String>();
                typed += &short;
                typed += dice.pick(&[" ", " ", "/", "* "]);
            }
            let query = Query::new(&typed);
            let limit = [ENOUGH, 40][dice.roll(2)];
            let expected = slowly(index, &query, limit);
            let mut got = costs(index, &query, limit);
            // With few found as typed, names spelt like it follow.
            if expected.len() < ENOUGH {
                got.truncate(expected.len());
            }
            assert_eq!(got, expected, "{typed:?}");
        }
    };
    check(&index);
    for entry in [3, 70, 200, 800] {
        index.remove(entry);
    }
    for at in 0..30 {
        let folder = index.add_folder(at, b"acme portal", 1, 0);
        index.add_file(folder, b"tax report.pdf", NOW - at * DAY, NOW);
        index.add_file(at, b"main_42.rs", NOW, NOW);
    }
    check(&index);
}
