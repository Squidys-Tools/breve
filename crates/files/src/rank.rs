//! How likely a file is to be the one looked for, before anything is typed: lower is likelier. A
//! file changed lately, near the top, with a short name, comes before an old one deep in a cache.
//! The same scale measures how well a name matches (`place`), so the two add up.

use crate::fold;

const DAY: u32 = 24 * 60 * 60;
/// Each doubling of a file's age costs this much.
const AGE: u32 = 5;
const DEPTH: u32 = 3;
/// In a hidden folder, or one that programs rather than people fill.
const NOISE: u32 = 50;

/// Folders, folded, whose contents nobody made by hand.
const MACHINE_MADE: [&[u8]; 23] = [
    b"node_modules",
    b"target",
    b"build",
    b"dist",
    b"out",
    b"obj",
    b"vendor",
    b"cache",
    b"caches",
    b"temp",
    b"tmp",
    b"logs",
    b"appdata",
    b"site-packages",
    b"__pycache__",
    b"locale",
    b"windows",
    b"programdata",
    b"program files",
    b"program files (x86)",
    b"usr",
    b"var",
    b"etc",
];

/// Extensions, folded, of files made by programs for programs.
const MACHINE_READ: [&[u8]; 16] = [
    b"o",
    b"obj",
    b"pyc",
    b"d",
    b"rlib",
    b"rmeta",
    b"class",
    b"tmp",
    b"log",
    b"lock",
    b"map",
    b"pdb",
    b"manifest",
    b"cat",
    b"mum",
    b"mui",
];

/// What being in this folder adds, on top of what its parent's place adds.
pub fn folder(name: &[u8]) -> u32 {
    let noisy = name.first() == Some(&b'.') || MACHINE_MADE.contains(&name);
    DEPTH + if noisy { NOISE } else { 0 }
}

/// What a name (folded) adds to the rank of the entries that have it.
pub fn name(name: &[u8]) -> u16 {
    let machine = MACHINE_READ.contains(&&name[fold::extension_at(name)..]);
    let hidden = name.first() == Some(&b'.');
    let length = name.len().min(80) as u16 / 2;
    length + if machine || hidden { NOISE as u16 } else { 0 }
}

/// The rank of an entry whose name adds `name`, whose folders add up to `place`, `age` seconds
/// after it was last changed.
pub fn entry(name: u16, place: u32, age: u32) -> u16 {
    let days = age / DAY;
    name + (place.min(400) + (u32::BITS - days.leading_zeros()) * AGE) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recent_shallow_short_name_comes_first() {
        let place = |folders: &[&str]| folders.iter().map(|name| folder(name.as_bytes())).sum();
        let year = 365 * DAY;
        let fresh = entry(name(b"report.pdf"), place(&["documents"]), DAY);
        assert!(fresh < entry(name(b"report.pdf"), place(&["documents"]), year));
        assert!(
            fresh
                < entry(
                    name(b"report-final-version.pdf"),
                    place(&["documents"]),
                    DAY
                )
        );
        assert!(
            fresh
                < entry(
                    name(b"report.pdf"),
                    place(&["documents", "work", "old"]),
                    DAY
                )
        );
        assert!(fresh < entry(name(b"report.o"), place(&["documents"]), DAY));
        let cached = entry(name(b"report.pdf"), place(&[".cache"]), 0);
        assert!(entry(name(b"report.pdf"), place(&["documents"]), year) < cached);
    }
}
