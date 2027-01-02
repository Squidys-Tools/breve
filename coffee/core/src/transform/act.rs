//! What Transform is told, by the system and by the person.

use std::path::PathBuf;

use model::transform::Action;
use model::transform_card::Made;

use super::{Choice, Clip, End, Field};

#[derive(Clone, Debug)]
pub enum Event {
    /// More files were picked in the system's own window for it.
    Picked(Vec<PathBuf>),
    Clip(Clip),
    /// File `at` of the run is this far, and is busy with something other than the action itself, as while a tool is
    /// fetched.
    Step(usize, f32, Option<String>),
    /// What the run made of file `at`.
    Made(usize, Made, PathBuf),
    /// It is over, and this is what goes on the ledge.
    Finished(Vec<PathBuf>),
    /// It is over with nothing made, for this reason, or because it was stopped.
    Ended(Option<String>),
}

#[derive(Clone, Debug)]
pub enum Act {
    Close,
    Remove(usize),
    /// Ask for more files.
    Add,
    Pick(Action),
    Choose(Choice, usize),
    /// Open the list of a choice, or put it away.
    List(Option<Choice>),
    Quality(f32),
    Range(End, f32),
    Type(Field, String),
    Run,
    Stop,
    /// The panel was dragged to this far from its corner.
    Drag(f32, f32),
    Hover(bool),
    Dismiss(usize),
    Copy(usize),
    OpenFile(usize),
}
