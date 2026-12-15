//! Windows path literals as the host spells them, so a path test runs the same everywhere.

use std::path::PathBuf;

#[cfg(windows)]
pub fn host(path: &str) -> PathBuf {
    PathBuf::from(path)
}

/// `C:\a\b` is `/a/b`, another drive's `D:\a` is `/mnt/d/a`, and a relative `a\b` is `a/b`.
#[cfg(not(windows))]
pub fn host(path: &str) -> PathBuf {
    let slashed = path.replace('\\', "/");
    let mut chars = slashed.chars();
    match (chars.next(), chars.next()) {
        (Some('C' | 'c'), Some(':')) => {
            PathBuf::from(format!("/{}", slashed[2..].trim_start_matches('/')))
        }
        (Some(drive), Some(':')) if drive.is_ascii_alphabetic() => PathBuf::from(format!(
            "/mnt/{}{}",
            drive.to_ascii_lowercase(),
            &slashed[2..]
        )),
        _ => PathBuf::from(slashed),
    }
}

pub fn hosts(paths: &[&str]) -> Vec<PathBuf> {
    paths.iter().map(|path| host(path)).collect()
}
