//! Times the index on real folders: building it, opening it, catching up, and searching.
//!
//!   cargo run --release -p breve-files --example bench -- <folder>... [-- <query>...]
//!
//! Everything under the folders is indexed, hidden files and caches too.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use files::{Library, Pace, Query, Scope};

const RUNS: usize = 25;

fn median(mut run: impl FnMut()) -> Duration {
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let started = Instant::now();
            run();
            started.elapsed()
        })
        .collect();
    times.sort_unstable();
    times[times.len() / 2]
}

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let roots: Vec<PathBuf> = args
        .by_ref()
        .take_while(|arg| arg != "--")
        .map(PathBuf::from)
        .collect();
    let queries: Vec<String> = args.collect();
    let scope = Scope {
        roots,
        hidden: true,
        caches: true,
        ..Scope::default()
    };
    println!("drives {:?}", files::drives());
    println!("built in {:?}", files::built_in_drives());
    let folder = std::env::temp_dir().join("breve-files-bench");
    let stop = AtomicBool::new(false);
    let mut library = Library::open(Some(folder.clone()), scope.clone());

    let started = Instant::now();
    library.refresh(Pace::Now, &stop)?;
    println!("built or caught up in {:.1?}", started.elapsed());
    let started = Instant::now();
    let mut library = Library::open(Some(folder), scope);
    println!("opened in {:.2?}", started.elapsed());
    let started = Instant::now();
    library.refresh(Pace::Now, &stop)?;
    println!("caught up in {:.1?}", started.elapsed());

    let Some(index) = library.index() else {
        return Ok(());
    };
    let bytes = index.file().as_bytes().len();
    println!(
        "{} files and folders, {:.1} MB, {:.1} bytes each\n",
        index.len(),
        bytes as f64 / 1e6,
        bytes as f64 / index.len().max(1) as f64
    );
    for typed in &queries {
        let mut found = Vec::new();
        let time = median(|| found = index.search(&Query::new(typed), 100));
        println!("{typed:<24} {:>4} found {time:>10.1?}", found.len());
        for &entry in found.iter().take(3) {
            println!("    {}", String::from_utf8_lossy(&index.path(entry, b'/')));
        }
    }
    Ok(())
}
