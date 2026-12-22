//! The window switcher, Alt+Tab rebuilt: a glass panel of every window's live thumbnail, most
//! recently used first, four to a row and three rows in view; Tab moves on, Shift+Tab back,
//! the arrows across the grid, and letting go of Alt switches. It never takes the focus: the keys
//! are read on their way to the app in front (`os::switcher`), and the thumbnails are DWM's. On
//! Linux a surface of its own hears the keys, and breve draws the thumbnails from copies.
//! The rules are `model::switcher`; the kit that turns it on is `kits::switcher`.

mod shape;
mod view;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, Global, RenderImage, Task, WindowHandle};
use image::{Frame, RgbaImage};

use crate::frame::{Popup, Shape, open_window, when_open};
use crate::os::switcher::{self as keys, Snap, Window};
use crate::{log, os};
use model::switcher::{Grid, Heard, Sizes};
use view::View;

/// The windows' pictures that breve draws itself, and their sizes.
type Pictures = HashMap<usize, (Arc<RenderImage>, (i32, i32))>;

/// Where the switcher is: opening takes a turn of GPUI's loop, and keys that come meanwhile
/// wait for the window.
#[derive(Default)]
enum Phase {
    #[default]
    Closed,
    Opening(Vec<Heard>),
    Open(WindowHandle<View>),
}

#[derive(Default)]
struct Switcher(Phase);

impl Global for Switcher {}

/// A program's icon, kept while breve runs.
#[derive(Clone)]
struct Program {
    icon: Option<Arc<RenderImage>>,
}

#[derive(Default)]
struct Programs(HashMap<PathBuf, Program>);

impl Global for Programs {}

/// Read Alt+Tab until the task is dropped.
pub(crate) fn listen(cx: &mut App) -> Task<()> {
    keys::listen(true);
    let heard = keys::heard();
    cx.spawn(async move |cx| {
        while let Ok(heard) = heard.recv().await {
            cx.update(|cx| on_heard(heard, cx));
        }
    })
}

/// Stop reading Alt+Tab, and put the switcher away if it is up.
pub(crate) fn stop(cx: &mut App) {
    keys::listen(false);
    on_heard(Heard::Cancel, cx);
}

fn on_heard(heard: Heard, cx: &mut App) {
    let phase = &mut cx.default_global::<Switcher>().0;
    match (phase, heard) {
        (Phase::Closed, Heard::Open { back }) => open(back, cx),
        (Phase::Closed, Heard::Go(_) | Heard::Commit | Heard::Cancel) => {}
        (Phase::Opening(queued), heard) => queued.push(heard),
        (Phase::Open(handle), heard) => {
            let handle = *handle;
            handle.update(cx, |view, _, cx| view.heard(heard, cx)).ok();
        }
    }
}

/// The switcher closed itself: forget its window.
fn closed(cx: &mut App) {
    cx.default_global::<Switcher>().0 = Phase::Closed;
    keys::closed();
}

fn open(back: bool, cx: &mut App) {
    let windows = keys::windows();
    let Some((_, work, scale)) = os::cursor_monitor() else {
        return closed(cx);
    };
    if windows.is_empty() {
        return closed(cx);
    }
    let grid = Grid::open(windows.len(), back);
    let room = (work.right - work.left, work.bottom - work.top);
    let sizes = Sizes::new(scale, grid.columns(), grid.rows_in_view(), room);
    let (width, height) = sizes.panel(grid.columns(), grid.rows_in_view());
    let center = ((work.left + work.right) / 2, (work.top + work.bottom) / 2);
    let programs = programs(&windows, (48.0 * scale).round() as u32, cx);
    let cell = sizes.cell(0, 0);
    let most = (cell.right - cell.left, cell.bottom - cell.top);
    let pictured = keys::follow(
        windows.iter().map(|shown| shown.id).collect(),
        (most.0 as u32, most.1 as u32),
    );
    let snaps: Pictures = (windows.iter())
        .filter(|shown| !shown.live)
        .filter_map(|shown| {
            let snap = keys::snap(shown.id)?;
            Some((shown.id, picture(&snap)?))
        })
        .collect();
    cx.default_global::<Switcher>().0 = Phase::Opening(Vec::new());
    let opening = open_window(
        cx,
        Popup {
            title: "Breve switcher",
            origin: (center.0 - width / 2, center.1 - height / 2),
            size: (width as f32 / scale, height as f32 / scale),
            scale,
            activate: false,
            shape: Shape::Panel,
        },
        move |hwnd, frame, _, cx| {
            if let Some(hwnd) = hwnd {
                os::bring_to_front(hwnd);
            }
            View::new(
                hwnd,
                frame,
                windows,
                grid,
                sizes,
                scale,
                programs,
                (snaps, pictured),
                cx,
            )
        },
    );
    when_open(cx, opening, |opened, cx| match opened {
        Ok(handle) => {
            let phase =
                std::mem::replace(&mut cx.default_global::<Switcher>().0, Phase::Open(handle));
            let Phase::Opening(queued) = phase else {
                return;
            };
            for heard in queued {
                on_heard(heard, cx);
            }
        }
        Err(err) => {
            log(&format!("the switcher could not open: {err}"));
            closed(cx);
        }
    });
}

/// The icons known for `windows`' programs, and a channel that brings the rest,
/// read on a thread of their own.
fn programs(
    windows: &[Window],
    icon_px: u32,
    cx: &mut App,
) -> (
    HashMap<PathBuf, Program>,
    async_channel::Receiver<(PathBuf, Program)>,
) {
    let known = &cx.default_global::<Programs>().0;
    let mut missing: Vec<PathBuf> = (windows.iter())
        .filter_map(|window| window.exe.clone())
        .filter(|exe| !known.contains_key(exe))
        .collect();
    missing.sort();
    missing.dedup();
    let have = known.clone();
    let (tx, rx) = async_channel::unbounded();
    if !missing.is_empty() {
        let spawned = std::thread::Builder::new()
            .name("breve-switcher-icons".into())
            .spawn(move || {
                os::with_mta(|| {
                    for exe in missing {
                        let icon = os::thumbnail::file(&exe, icon_px as i32).map(|pixels| {
                            Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
                        });
                        if tx.send_blocking((exe, Program { icon })).is_err() {
                            return;
                        }
                    }
                })
            });
        if let Err(err) = spawned {
            log(&format!("the switcher's icons: {err}"));
        }
    }
    (have, rx)
}

/// Keep a program read for the switcher's next opening.
fn remember(exe: PathBuf, program: Program, cx: &mut App) {
    cx.default_global::<Programs>().0.insert(exe, program);
}

/// A kept picture of a window, as GPUI draws it, and its size.
fn picture(snap: &Snap) -> Option<(Arc<RenderImage>, (i32, i32))> {
    // GPUI's images are BGRA, whatever the buffer's type says.
    let image = RgbaImage::from_raw(snap.width, snap.height, snap.bgra.clone())?;
    let size = (snap.width as i32, snap.height as i32);
    Some((Arc::new(RenderImage::new(vec![Frame::new(image)])), size))
}
