//! Running an action: a snapshot of the files and options goes to a worker thread, which leaves
//! every result beside its original under a free name and reports each file's progress and what
//! it made, for the result cards (`cards`). A failed or cancelled run deletes what it had made,
//! so nothing half-done is left behind. Who started it (`launch`) decides what happens next.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_channel::Receiver;
use gpui::{AsyncApp, Context, WindowHandle};

use super::cards::Cards;
use super::engines::{self, Work};
use super::{image, video};
use crate::log::{LogErr, MissingOk};
use crate::{archive, log, os};
use model::transform::{Action, Kind, combined_paths};
use model::transform_card::{Made, Sides};

/// One file going in.
#[derive(Clone)]
pub struct Input {
    pub path: PathBuf,
    pub kind: Kind,
}

enum Report {
    /// Card `index` is working; `label` replaces the action's own word, as while a tool is
    /// fetched.
    Step {
        index: usize,
        label: Option<String>,
        progress: f32,
    },
    Made {
        index: usize,
        made: Made,
        output: PathBuf,
    },
    Done(io::Result<Outcome>),
}

#[derive(Default)]
pub struct Outcome {
    pub outputs: Vec<PathBuf>,
    pub renamed: Vec<(PathBuf, PathBuf)>,
}

/// Claim the first free name: `create_new` makes it atomically, so a file that appears there
/// meanwhile is never overwritten.
pub fn reserve(candidates: impl Iterator<Item = PathBuf>) -> io::Result<PathBuf> {
    for path in candidates {
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "No free name for the result",
    ))
}

/// Run `make` into a reserved `out`, deleting `out` again if it fails.
pub fn into(out: PathBuf, make: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
    match make(&out) {
        Ok(()) => Ok(out),
        Err(err) => {
            fs::remove_file(&out).missing_ok().log_err();
            Err(err)
        }
    }
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "Cancelled")
}

/// A run on its worker thread: the flag that stops it, and its reports to the UI thread.
pub struct Running {
    pub cancel: Arc<AtomicBool>,
    reports: Receiver<Report>,
}

/// Start `work` on `inputs` on a worker thread of its own.
pub fn spawn(action: Action, work: Work, inputs: Vec<Input>) -> io::Result<Running> {
    log(&format!("transform {action:?} on {} files", inputs.len()));
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, reports) = async_channel::unbounded();
    let worker_cancel = cancel.clone();
    std::thread::Builder::new()
        .name("breve-transform".into())
        .spawn(move || {
            let tell = |report: Report| {
                tx.try_send(report).log_err();
            };
            let result = os::with_mta(|| run(action, &work, &inputs, &tell, &worker_cancel));
            tx.send_blocking(Report::Done(result)).log_err();
        })?;
    Ok(Running { cancel, reports })
}

impl Running {
    /// The next report: a step or a result goes to `cards`; the run's end is returned.
    pub async fn next(
        &self,
        cards: Option<WindowHandle<Cards>>,
        cx: &mut AsyncApp,
    ) -> io::Result<Outcome> {
        while let Ok(report) = self.reports.recv().await {
            let mut shown = |f: &dyn Fn(&mut Cards, &mut Context<Cards>)| {
                if let Some(cards) = cards {
                    cards.update(cx, |cards, _, cx| f(cards, cx)).ok();
                }
            };
            match report {
                Report::Step {
                    index,
                    label,
                    progress,
                } => shown(&|c, cx| c.step(index, label.clone(), progress, cx)),
                Report::Made {
                    index,
                    made,
                    output,
                } => shown(&|c, cx| c.made(index, made.clone(), output.clone(), cx)),
                Report::Done(result) => {
                    match &result {
                        Ok(outcome) => log(&format!(
                            "transform done: {} made, {} renamed",
                            outcome.outputs.len(),
                            outcome.renamed.len()
                        )),
                        Err(err) => log(&format!("transform failed: {err}")),
                    }
                    return result;
                }
            }
        }
        // The worker panicked: its end of the channel went without a word.
        Err(io::Error::other("Breve couldn't finish this one"))
    }
}

fn run(
    action: Action,
    work: &Work,
    inputs: &[Input],
    tell: &dyn Fn(Report),
    cancel: &AtomicBool,
) -> io::Result<Outcome> {
    let step = |index: usize, label: Option<String>, progress: f32| {
        tell(Report::Step {
            index,
            label,
            progress,
        })
    };
    let mut outcome = Outcome::default();
    match work {
        Work::Zip(name) => {
            step(0, None, 0.0);
            let sources: Vec<PathBuf> = inputs.iter().map(|i| i.path.clone()).collect();
            let candidates = combined_paths(&sources, name, "zip")
                .ok_or_else(|| io::Error::other("No folder to put the zip in"))?;
            let out = reserve(candidates)?;
            let mut percent = |percent: u8| step(0, None, f32::from(percent) / 100.0);
            outcome.outputs.push(into(out, |out| {
                let mut watch = archive::Watch::new(cancel, &mut percent);
                archive::compress_files(&sources, out, &mut watch)
            })?);
            tell(card(0, inputs, &outcome.outputs));
        }
        Work::Rename(names) => {
            step(0, None, 0.0);
            outcome.renamed = rename(inputs, names)?;
            if let (Some(input), Some(name)) = (inputs.first(), names.first()) {
                tell(Report::Made {
                    index: 0,
                    made: Made {
                        bytes: None,
                        sides: (None, None),
                        name: name.clone(),
                        renamed: outcome.renamed.len(),
                    },
                    output: input.path.with_file_name(name),
                });
            }
        }
        _ => {
            let note = |label: String, p: f32| step(0, Some(label), p);
            engines::prepare(work, inputs, &note, cancel)?;
            if action.combines() {
                outcome.outputs = engines::run_all(work, inputs, &note, cancel)?;
                tell(card(0, inputs, &outcome.outputs));
            } else {
                let _model = super::background::hold();
                for (i, input) in inputs.iter().enumerate() {
                    step(i, None, 0.0);
                    let progress = |p: f32| step(i, None, p);
                    let made = match cancel.load(Ordering::Relaxed) {
                        true => Err(cancelled()),
                        false => engines::run_one(work, input, &progress, cancel),
                    };
                    match made {
                        Ok(paths) => {
                            tell(card(i, std::slice::from_ref(input), &paths));
                            outcome.outputs.extend(paths);
                        }
                        // All or nothing: what the earlier files made goes too.
                        Err(err) => {
                            for path in &outcome.outputs {
                                fs::remove_file(path).missing_ok().log_err();
                            }
                            if inputs.len() == 1 || err.kind() == io::ErrorKind::Interrupted {
                                return Err(err);
                            }
                            let name = input.path.file_name().unwrap_or_default();
                            return Err(io::Error::new(
                                err.kind(),
                                format!("{}: {err}", name.to_string_lossy()),
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(outcome)
}

/// What card `index` shows for `outputs` made from `inputs`: sizes, and a picture's sides when
/// one file became one.
fn card(index: usize, inputs: &[Input], outputs: &[PathBuf]) -> Report {
    let bytes = |p: &Path| fs::metadata(p).map_or(0, |m| m.len());
    let before = inputs.iter().map(|i| bytes(&i.path)).sum();
    let after = outputs.iter().map(|p| bytes(p)).sum();
    let output = (outputs.first().cloned())
        .or_else(|| inputs.first().map(|i| i.path.clone()))
        .unwrap_or_default();
    let sides = match (inputs, outputs) {
        ([input], [out]) => (sides(&input.path, input.kind), sides(out, Kind::of(out))),
        _ => (None, None),
    };
    let name = output.file_name().unwrap_or_default();
    Report::Made {
        index,
        made: Made {
            bytes: Some((before, after)),
            sides,
            name: name.to_string_lossy().into_owned(),
            renamed: 0,
        },
        output,
    }
}

fn sides(path: &Path, kind: Kind) -> Option<Sides> {
    match kind {
        Kind::Image => (image::probe(path).ok())
            .filter(|i| i.width > 0)
            .map(|i| (i.width, i.height)),
        Kind::Video => (video::probe(path).ok()?.video).map(|v| (v.width, v.height)),
        _ => None,
    }
}

/// Rename each file in place. Every new name is checked first, so a clash stops the whole
/// rename before anything moves; only a change of case may land on the file's own name.
fn rename(inputs: &[Input], names: &[String]) -> io::Result<Vec<(PathBuf, PathBuf)>> {
    let mut moves = Vec::new();
    for (input, name) in inputs.iter().zip(names) {
        let parent = input
            .path
            .parent()
            .ok_or_else(|| io::Error::other("No folder"))?;
        let to = parent.join(name);
        let same =
            to.to_string_lossy().to_lowercase() == input.path.to_string_lossy().to_lowercase();
        if to.exists() && !same {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{name} already exists"),
            ));
        }
        if to != input.path {
            moves.push((input.path.clone(), to));
        }
    }
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (from, to) in moves {
        if let Err(err) = os::move_new(&from, &to) {
            // Put back what already moved, so a half-done rename doesn't scatter names.
            for (from, to) in done.iter().rev() {
                os::move_new(to, from).log_err();
            }
            return Err(err);
        }
        done.push((from, to));
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("breve-rename-{}-{tag}", std::process::id()));
        fs::remove_dir_all(&dir).missing_ok().log_err();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn inputs(dir: &Path, names: &[&str]) -> Vec<Input> {
        names
            .iter()
            .map(|n| {
                let path = dir.join(n);
                fs::write(&path, n).unwrap();
                Input {
                    path,
                    kind: Kind::Image,
                }
            })
            .collect()
    }

    #[test]
    fn a_rename_that_would_land_on_another_file_moves_nothing() {
        let dir = scratch("clash");
        let files = inputs(&dir, &["a.png", "b.png"]);
        fs::write(dir.join("Trip 02.png"), "theirs").unwrap();
        let names = ["Trip 01.png".to_string(), "Trip 02.png".to_string()];
        assert!(rename(&files, &names).is_err());
        assert!(dir.join("a.png").exists() && dir.join("b.png").exists());
        assert_eq!(
            fs::read_to_string(dir.join("Trip 02.png")).unwrap(),
            "theirs"
        );

        // A file that appears after the check is never replaced either.
        assert!(os::move_new(&dir.join("a.png"), &dir.join("Trip 02.png")).is_err());
        assert_eq!(
            fs::read_to_string(dir.join("Trip 02.png")).unwrap(),
            "theirs"
        );
        fs::remove_dir_all(&dir).missing_ok().log_err();
    }

    #[test]
    fn a_rename_may_change_only_the_case() {
        let dir = scratch("case");
        let files = inputs(&dir, &["trip.png"]);
        let moved = rename(&files, &["Trip.png".to_string()]).unwrap();
        assert_eq!(moved, [(dir.join("trip.png"), dir.join("Trip.png"))]);
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["Trip.png"]);
        fs::remove_dir_all(&dir).missing_ok().log_err();
    }
}
