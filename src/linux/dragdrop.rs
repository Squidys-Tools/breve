//! Files dragged out of breve and drags refused over it. GPUI carries a drag out on Wayland:
//! once a drag of an element leaves the window, it hands the files to the compositor.

#![expect(
    dead_code,
    reason = "no drop is refused on Linux yet; shared code matches on it"
)]

use std::io;
use std::path::PathBuf;

use gpui::{
    App, Div, Empty, ExternalDragPayload, FileDragPaths, IntoElement, Render, Stateful,
    StatefulInteractiveElement, Window, prelude::*,
};

use super::HWND;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragOutcome {
    Dropped,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropEvent {
    Refused { press: u32 },
}

pub fn watch_drop_refusals(_hwnd: HWND, _tx: async_channel::Sender<DropEvent>) {}

/// The drag was [`draggable`]'s, and GPUI's from here. Wayland says only that it ended, never
/// whether the files were taken, so nothing leaves the ledge.
pub fn drag_files_out(_hwnd: HWND, _paths: &[PathBuf]) -> io::Result<DragOutcome> {
    Ok(DragOutcome::Cancelled)
}

/// Lets `element` be dragged out of the window as the files `paths` gives as the drag starts.
pub fn draggable(
    element: Stateful<Div>,
    paths: impl Fn(&App) -> Vec<PathBuf> + 'static,
) -> Stateful<Div> {
    element
        .on_drag(Files, |_, _, _, cx| cx.new(|_| Unseen))
        .external_drag_payload(move |_: &Files, _, cx| {
            let paths = paths(cx);
            if paths.is_empty() {
                return None;
            }
            let entries = paths.into_iter().map(|path| {
                let folder = path.is_dir();
                (path, folder)
            });
            Some(ExternalDragPayload::Files(FileDragPaths::new(entries)))
        })
}

struct Files;

/// Inside the window the chip itself shows where it is going; outside, the compositor's cursor.
struct Unseen;

impl Render for Unseen {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        Empty
    }
}
