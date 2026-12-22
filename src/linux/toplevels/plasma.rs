//! The windows through KDE's `org_kde_plasma_window_management`.

use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_plasma::plasma_window_management::client::{
    org_kde_plasma_window::{self as handle, OrgKdePlasmaWindow},
    org_kde_plasma_window_management::{
        self as manager, OrgKdePlasmaWindowManagement, State as Flag,
    },
};

use super::{Handle, State, Toplevel, change, known, name_app};

pub(super) struct Window {
    proxy: OrgKdePlasmaWindow,
    /// KWin's id for it, which its picture is asked for by.
    pub uuid: String,
}

impl PartialEq for Window {
    fn eq(&self, other: &Self) -> bool {
        self.uuid == other.uuid
    }
}

impl Window {
    pub fn activate(&self) {
        // Both flags are to change: to active, and to not minimized.
        self.proxy.set_state(
            Flag::Active as u32 | Flag::Minimized as u32,
            Flag::Active as u32,
        );
    }

    pub fn close(&self) {
        self.proxy.close();
    }
}

fn has(flags: u32, wanted: Flag) -> bool {
    flags & wanted as u32 != 0
}

impl Dispatch<OrgKdePlasmaWindow, String> for State {
    fn event(
        _: &mut Self,
        proxy: &OrgKdePlasmaWindow,
        event: handle::Event,
        uuid: &String,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let this = Handle::Plasma(Window {
            proxy: proxy.clone(),
            uuid: uuid.clone(),
        });
        match event {
            handle::Event::TitleChanged { title } => change(&this, |window| window.title = title),
            handle::Event::AppIdChanged { app_id } => name_app(&this, app_id),
            handle::Event::StateChanged { flags } => {
                let active = has(flags, Flag::Active);
                change(&this, |window| {
                    window.in_front = active && has(flags, Flag::Fullscreen);
                    window.minimized = has(flags, Flag::Minimized);
                    window.skipped = has(flags, Flag::Skipswitcher);
                });
                if active {
                    known().raise(|window| window.handle == this);
                }
            }
            handle::Event::Unmapped => {
                known().closed(|window| window.handle == this);
                proxy.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for State {
    fn event(
        _: &mut Self,
        manager: &OrgKdePlasmaWindowManagement,
        event: manager::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let manager::Event::WindowWithUuid { uuid, .. } = event {
            let proxy = manager.get_window_by_uuid(uuid.clone(), queue, uuid.clone());
            known().opened(Toplevel::new(Handle::Plasma(Window { proxy, uuid })));
        }
    }
}
