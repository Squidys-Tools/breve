use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant as Clock;

use model::launcher::favorites::Favorites;
use model::launcher::frecency::Frecency;
use model::launcher::list::{Prepared, listed};
use model::launcher::{Entry, Kind};

const ENTRIES: usize = 1_000;
const ITERATIONS: u32 = 300;
const LIMIT: usize = 20;
const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

const REAL_NAMES: &[&str] = &[
    "Visual Studio Code",
    "Visual Studio 2022",
    "Steam",
    "Spotify",
    "Settings",
    "Snipping Tool",
    "PowerShell",
    "Windows PowerShell ISE",
    "Notepad",
    "Notepad++",
    "Command Prompt",
    "Calculator",
    "Microsoft Edge",
    "Windows Terminal",
    "File Explorer",
    "Task Manager",
    "Paint",
    "Obsidian",
    "Discord",
    "Firefox",
];

fn main() {
    let entries = synthetic_entries();
    let mut favorites = Favorites::default();
    for index in [2, 117, 438] {
        favorites.add(&entries[index].id);
    }
    let frecency = frecency(&entries);
    let prepared = Prepared::new(&entries);

    println!(
        "mean microseconds per call, {ENTRIES} entries, {ITERATIONS} iterations, limit {LIMIT}"
    );
    println!("query     one-shot listed   Prepared::listed   rows");
    for query in ["v", "vs", "vsc", "visual", "note", "zzzz"] {
        let (one_shot, rows) = mean_microseconds(ITERATIONS, || {
            listed(&entries, query, &favorites, &frecency, NOW, LIMIT).len()
        });
        let (prepared_time, prepared_rows) = mean_microseconds(ITERATIONS, || {
            prepared
                .listed(query, &favorites, &frecency, NOW, LIMIT)
                .len()
        });
        assert_eq!(rows, prepared_rows);
        println!("{query:<9} {one_shot:>14.1} {prepared_time:>16.1} {rows:>7}");
    }
}

fn mean_microseconds(iterations: u32, mut run: impl FnMut() -> usize) -> (f64, usize) {
    for _ in 0..20 {
        black_box(run());
    }
    let started = Clock::now();
    let mut rows = 0;
    for _ in 0..iterations {
        rows = black_box(run());
    }
    let elapsed = started.elapsed();
    (
        elapsed.as_secs_f64() * 1_000_000.0 / f64::from(iterations),
        rows,
    )
}

fn frecency(entries: &[Entry]) -> Frecency {
    let mut frecency = Frecency::default();
    for index in (0..entries.len()).step_by(19) {
        let launches = index % 7 + 1;
        let when = NOW - (index % 11) as u64 * DAY;
        for _ in 0..launches {
            frecency.record(&entries[index].id, when);
        }
    }
    frecency
}

fn synthetic_entries() -> Vec<Entry> {
    let mut entries = Vec::with_capacity(ENTRIES);
    for name in REAL_NAMES {
        entries.push(synthetic(entries.len(), name));
    }

    let vendors = [
        "Microsoft",
        "Visual",
        "Windows",
        "Adobe",
        "JetBrains",
        "Google",
        "Mozilla",
        "Apple",
        "Open",
        "GNU",
        "Portable",
        "Advanced",
    ];
    let products = [
        "Studio",
        "Office",
        "PowerShell",
        "Terminal",
        "Photoshop",
        "WebStorm",
        "Chrome",
        "Firefox",
        "iTunes",
        "Emacs",
        "Notepad++",
        "OneNote",
        "Media Player",
        "File Commander",
        "System Monitor",
        "Image Editor",
        "Code Tools",
        "Package Manager",
    ];
    let editions = ["", "Pro", "2022", "Community", "Beta"];
    'generated: for vendor in vendors {
        for product in products {
            for edition in editions {
                if entries.len() == ENTRIES {
                    break 'generated;
                }
                let name = if edition.is_empty() {
                    format!("{vendor} {product}")
                } else {
                    format!("{vendor} {product} {edition}")
                };
                entries.push(synthetic(entries.len(), &name));
            }
        }
    }
    entries
}

fn synthetic(index: usize, name: &str) -> Entry {
    let command = index.is_multiple_of(23);
    Entry {
        id: if command {
            format!("breve:command{index}")
        } else {
            format!("app:{index}")
        },
        name: name.into(),
        kind: if command { Kind::Command } else { Kind::App },
        path: if command {
            None
        } else {
            Some(PathBuf::from(format!(r"C:\Apps\App{index}.exe")))
        },
    }
}
