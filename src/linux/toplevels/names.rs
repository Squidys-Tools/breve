//! The compositor's other list of the same windows, `ext-foreign-toplevel-list`: only it has the
//! identifiers a window's picture is asked for by, and only the wlr one says which is in front.

use std::sync::{Mutex, MutexGuard};

use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1::{self as handle, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self as list, ExtForeignToplevelListV1},
};

use super::State;
use model::switcher::pair;

/// In the order they came.
static NAMED: Mutex<Vec<Named>> = Mutex::new(Vec::new());

struct Named {
    handle: ExtForeignToplevelHandleV1,
    identifier: String,
    /// Its app's id and its title.
    name: (String, String),
}

fn named() -> MutexGuard<'static, Vec<Named>> {
    NAMED.lock().unwrap_or_else(|err| err.into_inner())
}

/// The identifiers of `windows`, each with its app's id and its title, in the order they came.
pub(super) fn identify(windows: Vec<(usize, (String, String))>) -> Vec<(usize, String)> {
    let named = named();
    let theirs: Vec<_> = named.iter().map(|window| window.name.clone()).collect();
    let (ids, ours): (Vec<_>, Vec<_>) = windows.into_iter().unzip();
    (ids.into_iter().zip(pair(&ours, &theirs)))
        .filter_map(|(id, at)| Some((id, named[at?].identifier.clone())))
        .collect()
}

pub(super) fn clear() {
    named().clear();
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for State {
    fn event(
        _: &mut Self,
        proxy: &ExtForeignToplevelHandleV1,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut named = named();
        let Some(at) = named.iter().position(|window| window.handle == *proxy) else {
            return;
        };
        match event {
            handle::Event::Identifier { identifier } => named[at].identifier = identifier,
            handle::Event::AppId { app_id } => named[at].name.0 = app_id,
            handle::Event::Title { title } => named[at].name.1 = title,
            handle::Event::Closed => {
                named.remove(at);
                proxy.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: list::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let list::Event::Toplevel { toplevel } = event {
            named().push(Named {
                handle: toplevel,
                identifier: String::new(),
                name: Default::default(),
            });
        }
    }

    event_created_child!(State, ExtForeignToplevelListV1, [
        list::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ())
    ]);
}
