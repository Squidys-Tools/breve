//! The window in front as KWin's script last told of it, and sending it to its place.

use std::sync::{Mutex, MutexGuard};

use gpui_platform_linux::layer_move;

use super::super::Front;
use super::script::Link;
use crate::log::LogErr;
use crate::os::toplevels;
use crate::veil::Display;
use model::arrange::Placement;
use model::arrange::kwin::Desk;
use model::float::Rect;

static DESK: Mutex<Option<Desk>> = Mutex::new(None);
/// Where the pointer was, until asked for: after that a veil follows it.
static POINTER: Mutex<Option<(i32, i32)>> = Mutex::new(None);

fn desk() -> MutexGuard<'static, Option<Desk>> {
    DESK.lock().unwrap_or_else(|err| err.into_inner())
}

pub(super) fn remember(told: Desk) {
    *POINTER.lock().unwrap_or_else(|err| err.into_inner()) = Some(told.pointer);
    *desk() = Some(told);
}

pub fn front() -> Option<Front> {
    let (window, app) = desk()
        .as_ref()
        .map(|desk| (desk.window, desk.app.clone()))?;
    Some(Front {
        window,
        exe: toplevels::icon(&app),
    })
}

pub fn pointer() -> Option<(i32, i32)> {
    POINTER.lock().unwrap_or_else(|err| err.into_inner()).take()
}

pub fn displays() -> Vec<Display> {
    let names = layer_move::display_names();
    let id_of = |name: &str| {
        let named = names.iter().find(|(_, known)| known == name);
        named.map(|(id, _)| *id)
    };
    (desk().iter().flat_map(|desk| &desk.screens))
        .map(|screen| (id_of(&screen.name), screen.area, screen.scale))
        .collect()
}

pub fn work_area(area: Rect) -> Rect {
    (desk().iter().flat_map(|desk| &desk.screens))
        .find(|screen| screen.area == area)
        .map_or(area, |screen| screen.work)
}

/// Waits for KWin.
pub fn place(id: usize, to: Placement) {
    let order = desk().as_ref().and_then(|desk| desk.order(id, to));
    if let Some(order) = order {
        Link::new().and_then(|link| link.place(&order)).log_err();
    }
}
