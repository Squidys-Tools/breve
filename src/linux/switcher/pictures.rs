//! The windows' pictures, live while the switcher is open and the last of each kept for its next
//! opening. A compositor that hands out no window's picture leaves the cards their icons.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use gpui_glass::window_pictures::{Follower, Names, follow as follow_windows};

use crate::log::LogErr;
use crate::os::toplevels;

pub struct Snap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

static SNAPS: Mutex<Option<HashMap<usize, Arc<Snap>>>> = Mutex::new(None);
static FOLLOWER: Mutex<Option<Follower>> = Mutex::new(None);

fn snaps() -> MutexGuard<'static, Option<HashMap<usize, Arc<Snap>>>> {
    SNAPS.lock().unwrap_or_else(|err| err.into_inner())
}

/// The last picture of window `id`, if there was one.
pub fn snap(id: usize) -> Option<Arc<Snap>> {
    snaps().as_ref()?.get(&id).cloned()
}

fn names(windows: &[(usize, String)]) -> Vec<String> {
    windows.iter().map(|(_, name)| name.clone()).collect()
}

/// Picture the windows in `ids`, at most `most` pixels each, until [`stop`]: tells of each new one.
pub fn follow(ids: Vec<usize>, most: (u32, u32)) -> async_channel::Receiver<usize> {
    let (tell, told) = async_channel::bounded(1);
    (snaps().get_or_insert_default()).retain(|id, _| ids.contains(id));
    let (windows, named) = match toplevels::identifiers(&ids) {
        Names::Toplevels(windows) => (Names::Toplevels(names(&windows)), windows),
        Names::KWin(windows) => (Names::KWin(names(&windows)), windows),
    };
    if !named.is_empty() {
        let named: HashMap<String, usize> =
            named.into_iter().map(|(id, name)| (name, id)).collect();
        let follower = follow_windows(windows, most, move |name, image| {
            let Some(&id) = named.get(name) else {
                return true;
            };
            let snap = Snap {
                width: image.width,
                height: image.height,
                bgra: image.bgra,
            };
            if let Some(snaps) = snaps().as_mut() {
                snaps.insert(id, Arc::new(snap));
            }
            tell.send_blocking(id).is_ok()
        });
        *FOLLOWER.lock().unwrap_or_else(|err| err.into_inner()) = follower.log_err();
    }
    told
}

/// Stop following, keeping the pictures.
pub(super) fn stop() {
    (FOLLOWER.lock().unwrap_or_else(|err| err.into_inner())).take();
}

/// The switcher is off: drop the pictures too.
pub(super) fn forget() {
    stop();
    *snaps() = None;
}
