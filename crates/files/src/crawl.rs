//! Reading everything under some folders, without getting in the way of anything else.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};

use crate::builder;
use crate::os::{self, Listing};
use crate::scope::Rules;
use crate::tree::{NO_PARENT, Tree};

/// Reading whole drives takes minutes, most of it in Windows and its virus scanner, so it is done on
/// few cores rather than fast. A slow disk is no quicker with more.
const READERS: usize = 2;

/// How much of the machine looking for changes may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// Someone is waiting for it.
    Now,
    /// Behind everything else that runs.
    Background,
}

impl Pace {
    pub(crate) fn threads(self) -> usize {
        let cores = std::thread::available_parallelism().map_or(2, usize::from);
        match self {
            Pace::Now => cores.min(8),
            Pace::Background => (cores / 2).clamp(1, 4),
        }
    }

    pub(crate) fn start_thread(self) {
        match self {
            Pace::Now => {}
            Pace::Background => os::lower_priority(),
        }
    }
}

/// Run `work`, and what it spreads over several threads, on as few cores as reading gets.
pub(crate) fn gently<T: Send>(work: impl FnOnce() -> T + Send) -> io::Result<T> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(READERS)
        .thread_name(|_| "breve-files".to_owned())
        .start_handler(|_| os::lower_priority())
        .build()
        .map_err(io::Error::other)?;
    Ok(pool.install(work))
}

/// A folder to read, found in folder `parent` of the tree.
struct Job {
    path: PathBuf,
    parent: u32,
    name: Vec<u8>,
}

/// What the threads share. They put what they read straight into one tree: a part for each, put
/// together at the end, would take twice the memory.
#[derive(Default)]
struct Reading {
    jobs: Vec<Job>,
    /// Threads reading a folder, which may lead to more.
    busy: usize,
    tree: Tree,
}

/// Everything under `roots`, each with its whole path as its name. Stops early, with what it has
/// so far, once `stop` is set, and with an error past `most` bytes of names.
pub(crate) fn crawl(
    roots: &[PathBuf],
    rules: &Rules,
    stop: &AtomicBool,
    most: usize,
) -> io::Result<Tree> {
    let jobs = roots.iter().map(|root| Job {
        name: root.as_os_str().as_encoded_bytes().to_vec(),
        path: root.clone(),
        parent: NO_PARENT,
    });
    let reading = Mutex::new(Reading {
        jobs: jobs.collect(),
        ..Reading::default()
    });
    let more = Condvar::new();
    std::thread::scope(|scope| {
        for _ in 0..READERS {
            scope.spawn(|| {
                os::lower_priority();
                work(&reading, &more, rules, stop, most);
            });
        }
    });
    let mut tree = (reading.into_inner().unwrap_or_else(|err| err.into_inner())).tree;
    if tree.text.len() > most {
        return Err(builder::too_many());
    }
    // Growing left up to as much again unused, which Windows counts as taken.
    tree.text.shrink_to_fit();
    tree.folders.shrink_to_fit();
    // With room for the folders too, for the index's entries to take its place.
    tree.files.reserve_exact(tree.folders.len());
    tree.files.shrink_to(tree.len());
    Ok(tree)
}

fn work(reading: &Mutex<Reading>, more: &Condvar, rules: &Rules, stop: &AtomicBool, most: usize) {
    let mut listing = Listing::default();
    let mut shared = reading.lock().unwrap_or_else(|err| err.into_inner());
    loop {
        let Some(job) = shared.jobs.pop() else {
            if shared.busy == 0 {
                return;
            }
            shared = more.wait(shared).unwrap_or_else(|err| err.into_inner());
            continue;
        };
        shared.busy += 1;
        drop(shared);
        let is_read = !stop.load(Ordering::Relaxed);
        if is_read {
            read(&job, rules, &mut listing);
        }
        shared = reading.lock().unwrap_or_else(|err| err.into_inner());
        shared.busy -= 1;
        if is_read && shared.tree.text.len() <= most {
            shared.take_in(&job, &listing);
        } else {
            shared.jobs.clear();
        }
        if shared.busy == 0 || shared.jobs.len() > 1 {
            more.notify_all();
        }
    }
}

/// What is in the folder, less what isn't indexed.
fn read(job: &Job, rules: &Rules, listing: &mut Listing) {
    // A folder that can't be read is listed as empty, and tried again when it changes.
    if os::list(&job.path, listing).is_err() {
        listing.items.clear();
        listing.stamp = os::stamp(&job.path).unwrap_or(0);
    }
    if is_cache(rules, listing) {
        listing.items.clear();
        return;
    }
    let mut items = std::mem::take(&mut listing.items);
    items.retain(|item| rules.takes(&job.path, item, listing.name(item)));
    listing.items = items;
}

impl Reading {
    fn take_in(&mut self, job: &Job, listing: &Listing) {
        let folder = (self.tree).folder(job.parent, &job.name, listing.stamp, listing.number);
        for item in &listing.items {
            let name = listing.name(item);
            if item.folder {
                self.jobs.push(Job {
                    path: os::join(&job.path, name),
                    parent: folder,
                    name: name.to_vec(),
                });
            } else {
                self.tree.file(folder, name, item.modified);
            }
        }
    }
}

/// Whether what is in the folder is a cache's, and left out.
pub(crate) fn is_cache(rules: &Rules, listing: &Listing) -> bool {
    (listing.items.iter()).any(|item| !item.folder && rules.is_cache_tag(listing.name(item)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::Scope;

    #[test]
    fn more_names_than_an_index_holds_are_an_error() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let rules = Rules::new(&Scope::default());
        let crawl = |most| {
            let stop = AtomicBool::new(false);
            crawl(std::slice::from_ref(&root), &rules, &stop, most)
        };
        let whole = crawl(u32::MAX as usize).unwrap();
        assert_eq!(crawl(whole.text.len()).unwrap().len(), whole.len());
        let err = crawl(whole.text.len() - 1).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::FileTooLarge);
    }
}
