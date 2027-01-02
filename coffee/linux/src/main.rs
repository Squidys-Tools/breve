//! breve on Linux, drawn by Coffee.
//!
//! The Coffee that is public draws on Apple's systems and in a browser page. Its browser half is plain Rust that asks a
//! page for about twenty things (`imports`) and is told about a dozen (`exports`). Here a layer surface, OpenGL ES and the
//! system's fonts stand in for the page. When Coffee has a Linux half of its own, this crate is what goes.

mod atlas;
mod calls;
mod desk;
mod editor;
mod egl;
mod exports;
mod faces;
mod failure;
mod hanging;
mod imports;
mod input;
mod keys;
mod letters;
mod paint;
mod pane;
mod pictures;
mod pointer;
mod scaling;
mod texture;
mod window;

use std::process::ExitCode;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let done = match words.as_slice() {
        [] => window::run(),
        words => calls::call(&words.join(" ")),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("breve: {failure}");
            ExitCode::FAILURE
        }
    }
}
