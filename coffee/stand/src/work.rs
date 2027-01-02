//! Transform's work as the stand-in system does it: nothing is read or written, and each file takes as long as it takes to
//! see.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use breve_core::transform::{Clip, Event as Said, Field, Job};
use breve_core::{Event, Picture};
use model::transform::{Action, combined_paths, rename_targets, result_paths};
use model::transform_card::Made;

use crate::host::{size_of, sunset};

const STEP: Duration = Duration::from_millis(90);
const STEPS: u32 = 16;
/// How long the made-up clip is.
const SECONDS: f32 = 48.0;
const SIDES: (u32, u32) = (4032, 2688);

/// What the stand-in will say, and when, soonest first.
#[derive(Default)]
pub struct Work(Vec<(Instant, Said)>);

impl Work {
    pub fn run(&mut self, job: &Job, now: Instant) {
        let mut at = now;
        let mut made = Vec::new();
        let one = job.action.combines() || job.action == Action::Rename;
        let cards = if one { 1 } else { job.files.len() };
        for card in 0..cards {
            for step in 0..STEPS {
                at += STEP;
                let done = step as f32 / STEPS as f32;
                self.0.push((at, Said::Step(card, done, None)));
            }
            let Some((result, path)) = result(job, card) else {
                continue;
            };
            made.push(path.clone());
            self.0.push((at + STEP, Said::Made(card, result, path)));
        }
        self.0.push((at + STEP * 2, Said::Finished(made)));
    }

    pub fn stop(&mut self, now: Instant) {
        self.0 = vec![(now, Said::Ended(None))];
    }

    /// Say what is due, and when there is more.
    pub fn due(&mut self, now: Instant, answers: &mut Vec<Event>) -> Option<Instant> {
        let count = self.0.iter().take_while(|(at, _)| *at <= now).count();
        answers.extend(
            self.0
                .drain(..count)
                .map(|(_, said)| Event::Transform(said)),
        );
        self.0.first().map(|(at, _)| *at)
    }
}

/// What came of file `at`, or of all of them together.
fn result(job: &Job, at: usize) -> Option<(Made, PathBuf)> {
    let source = job.files.get(at)?;
    let named = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
    };
    if job.action == Action::Rename {
        let name = job.options.typed(Field::Rename);
        let name = rename_targets(&job.files, name, 1).into_iter().next()?;
        let made = Made {
            bytes: None,
            sides: (None, None),
            name: name.clone(),
            renamed: job.files.len(),
        };
        return Some((made, source.with_file_name(name)));
    }
    let before = match job.action.combines() {
        true => job.files.iter().map(|file| size_of(file)).sum(),
        false => size_of(source),
    };
    let was = source.extension().unwrap_or_default().to_string_lossy();
    let (ext, share) = match job.action {
        Action::Compress => (&*was, 0.27),
        Action::Convert => ("webp", 0.41),
        Action::Resize => (&*was, 0.22),
        Action::Trim => (&*was, job.options.range.1 - job.options.range.0),
        Action::MakeGif => ("gif", 0.12),
        Action::RemoveBackground => ("png", 1.3),
        Action::Rotate | Action::RemoveMetadata => (&*was, 0.99),
        Action::CombinePdf => ("pdf", 0.98),
        Action::Zip => ("zip", 0.91),
        // Answered above.
        Action::Rename => return None,
    };
    let path = match job.action.combines() {
        true => combined_paths(&job.files, job.options.typed(Field::ZipName), ext)?.next()?,
        false => result_paths(source, job.action, ext)?.next()?,
    };
    let sides = match job.action {
        Action::Resize => (Some(SIDES), Some((SIDES.0 / 2, SIDES.1 / 2))),
        Action::Rotate => (Some(SIDES), Some((SIDES.1, SIDES.0))),
        Action::Compress
        | Action::Convert
        | Action::Trim
        | Action::MakeGif
        | Action::RemoveBackground
        | Action::RemoveMetadata
        | Action::CombinePdf
        | Action::Zip
        | Action::Rename => (None, None),
    };
    let after = (before as f64 * f64::from(share)) as u64;
    let made = Made {
        bytes: Some((before, after)),
        sides,
        name: named(&path)?,
        renamed: 0,
    };
    Some((made, path))
}

pub fn clip(path: PathBuf) -> Event {
    let frames: Vec<Picture> = (0..8).map(|at| sunset(72, 44, at as f32 * 2.0)).collect();
    Event::Transform(Said::Clip(Clip {
        path,
        seconds: SECONDS,
        frames,
    }))
}
