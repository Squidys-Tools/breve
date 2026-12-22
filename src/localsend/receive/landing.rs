//! Where received files go: the Downloads folder, each under a name that is still free. A folder
//! that was sent is made anew there, whatever has its name already.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use crate::archive::{reserve, reserve_dir};
use crate::log::{LogErr, MissingOk};
use crate::os;
use model::localsend::receive::places;

pub struct Landing {
    dir: PathBuf,
    /// The folders made for this transfer, by the name they were sent under.
    folders: Vec<(String, PathBuf)>,
    /// What came, for the ledge: files, and folders once something is in them.
    landed: Vec<PathBuf>,
}

/// A file being written.
pub struct Target {
    pub path: PathBuf,
    /// The folder on the ledge it is in, if any.
    folder: Option<PathBuf>,
}

impl Landing {
    pub fn new() -> io::Result<Landing> {
        let dir = (os::folder::downloads())
            .ok_or_else(|| io::Error::other("There is no Downloads folder"))?;
        Ok(Landing {
            dir,
            folders: Vec::new(),
            landed: Vec::new(),
        })
    }

    /// Claim a place for the file that was sent as `parts`: its folders, then its name.
    pub fn claim(&mut self, parts: &[String]) -> io::Result<(Target, File)> {
        let (top, within) = match parts {
            [] => return Err(io::ErrorKind::InvalidInput.into()),
            [name] => {
                let (path, file) = reserve(places(&self.dir, name, false))?;
                return Ok((Target { path, folder: None }, file));
            }
            [top, within @ ..] => (top, within),
        };
        let folder = match self.folders.iter().find(|(sent, _)| sent == top) {
            Some((_, made)) => made.clone(),
            None => {
                let made = reserve_dir(places(&self.dir, top, true))?;
                self.folders.push((top.clone(), made.clone()));
                made
            }
        };
        let mut inner = folder.clone();
        let (name, folders) = within.split_last().ok_or(io::ErrorKind::InvalidInput)?;
        inner.extend(folders);
        fs::create_dir_all(&inner)?;
        let (path, file) = reserve(places(&inner, name, false))?;
        let folder = Some(folder);
        Ok((Target { path, folder }, file))
    }

    pub fn keep(&mut self, target: Target) {
        let shown = target.folder.unwrap_or(target.path);
        if !self.landed.contains(&shown) {
            self.landed.push(shown);
        }
    }

    pub fn landed(self) -> Vec<PathBuf> {
        self.landed
    }
}

impl Target {
    /// Remove what there is of it, and the folders made for it that are empty again.
    pub fn discard(&self) {
        fs::remove_file(&self.path).missing_ok().log_err();
        let Some(top) = &self.folder else {
            return;
        };
        let above = self.path.ancestors().skip(1);
        for folder in above.take_while(|folder: &&Path| folder.starts_with(top)) {
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn landing(tag: &str) -> Landing {
        let dir = std::env::temp_dir().join(format!("breve-test-{}-{tag}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Landing {
            dir,
            folders: Vec::new(),
            landed: Vec::new(),
        }
    }

    fn parts(name: &str) -> Vec<String> {
        name.split('/').map(str::to_owned).collect()
    }

    #[test]
    fn nothing_there_is_overwritten_or_mixed_into() {
        let mut landing = landing("landing-names");
        let dir = landing.dir.clone();
        fs::write(dir.join("a.txt"), "mine").unwrap();
        fs::create_dir_all(dir.join("trip")).unwrap();
        for name in ["a.txt", "trip/day/b.txt", "trip/c.txt"] {
            let (target, _) = landing.claim(&parts(name)).unwrap();
            landing.keep(target);
        }
        assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"mine");
        assert_eq!(fs::read_dir(dir.join("trip")).unwrap().count(), 0);
        assert!(dir.join("trip (2)/day/b.txt").exists());
        assert_eq!(
            landing.landed(),
            [dir.join("a (2).txt"), dir.join("trip (2)")]
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_given_up_leaves_nothing_behind() {
        let mut landing = landing("landing-discard");
        let dir = landing.dir.clone();
        let (kept, _) = landing.claim(&parts("trip/a.txt")).unwrap();
        landing.keep(kept);
        for name in ["trip/day/b.txt", "other/x/y/c.txt", "d.txt"] {
            landing.claim(&parts(name)).unwrap().0.discard();
        }
        let left: Vec<_> = (fs::read_dir(&dir).unwrap())
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["trip"]);
        assert_eq!(fs::read_dir(dir.join("trip")).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
