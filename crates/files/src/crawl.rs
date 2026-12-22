//! Reading everything under some folders, on several threads.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};

use crate::builder;
use crate::os::{self, Listing};
use crate::scope::Rules;
use crate::tree::{NO_PARENT, Part, Tree};

/// How much of the machine reading may take.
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

/// A folder to read, found in folder `parent`.
struct Job {
    path: PathBuf,
    parent: u32,
    name: Vec<u8>,
    /// Its number in the tree.
    number: u32,
}

#[derive(Default)]
struct Queue {
    jobs: Vec<Job>,
    /// Folders numbered so far.
    count: u32,
    /// Threads reading a folder, which may lead to more.
    busy: usize,
    /// Bytes of names read so far.
    text: usize,
}

/// Everything under `roots`, each with its whole path as its name. Stops early, with what it has
/// so far, once `stop` is set, and with an error past `most` bytes of names.
pub(crate) fn crawl(
    roots: &[PathBuf],
    rules: &Rules,
    pace: Pace,
    stop: &AtomicBool,
    most: usize,
) -> io::Result<Tree> {
    let mut queue = Queue::default();
    for root in roots {
        queue.jobs.push(Job {
            name: root.as_os_str().as_encoded_bytes().to_vec(),
            path: root.clone(),
            parent: NO_PARENT,
            number: queue.count,
        });
        queue.count += 1;
    }
    let queue = Mutex::new(queue);
    let more = Condvar::new();
    let parts: Vec<Part> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..pace.threads())
            .map(|_| {
                scope.spawn(|| {
                    pace.start_thread();
                    work(&queue, &more, rules, stop, most)
                })
            })
            .collect();
        (threads.into_iter())
            .filter_map(|thread| thread.join().ok())
            .collect()
    });
    if queue.into_inner().is_ok_and(|queue| queue.text > most) {
        return Err(builder::too_many());
    }
    Ok(Tree::merge(parts))
}

fn work(
    queue: &Mutex<Queue>,
    more: &Condvar,
    rules: &Rules,
    stop: &AtomicBool,
    most: usize,
) -> Part {
    let mut part = Part::default();
    let mut listing = Listing::default();
    let mut found: Vec<Job> = Vec::new();
    loop {
        let job = {
            let mut queue = queue.lock().unwrap_or_else(|err| err.into_inner());
            loop {
                if let Some(job) = queue.jobs.pop() {
                    queue.busy += 1;
                    break job;
                }
                if queue.busy == 0 {
                    return part;
                }
                queue = more.wait(queue).unwrap_or_else(|err| err.into_inner());
            }
        };
        let before = part.text();
        if !stop.load(Ordering::Relaxed) {
            read(&job, rules, &mut listing, &mut part, &mut found);
        }
        let mut queue = queue.lock().unwrap_or_else(|err| err.into_inner());
        queue.busy -= 1;
        queue.text += part.text() - before;
        if queue.text > most {
            queue.jobs.clear();
            found.clear();
        }
        for mut job in found.drain(..) {
            job.number = queue.count;
            queue.count += 1;
            queue.jobs.push(job);
        }
        if queue.busy == 0 || queue.jobs.len() > 1 {
            more.notify_all();
        }
    }
}

fn read(job: &Job, rules: &Rules, listing: &mut Listing, part: &mut Part, found: &mut Vec<Job>) {
    // A folder that can't be read is listed as empty, and tried again when it changes.
    if os::list(&job.path, listing).is_err() {
        listing.items.clear();
        listing.stamp = os::stamp(&job.path).unwrap_or(0);
    }
    part.folder(
        job.number,
        job.parent,
        &job.name,
        listing.stamp,
        listing.number,
    );
    if is_cache(rules, listing) {
        return;
    }
    for item in &listing.items {
        let name = listing.name(item);
        if !rules.takes(&job.path, item, name) {
            continue;
        }
        if item.folder {
            found.push(Job {
                path: os::join(&job.path, name),
                parent: job.number,
                name: name.to_vec(),
                number: 0,
            });
        } else {
            part.file(job.number, name, item.modified);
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
            crawl(std::slice::from_ref(&root), &rules, Pace::Now, &stop, most)
        };
        let whole = crawl(u32::MAX as usize).unwrap();
        assert_eq!(crawl(whole.text.len()).unwrap().len(), whole.len());
        let err = crawl(whole.text.len() - 1).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::FileTooLarge);
    }
}
