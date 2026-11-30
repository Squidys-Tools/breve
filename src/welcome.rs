//! The first-run hint: on topsy's first launch the notch drops down once with the welcome HUD,
//! so a new user sees that it is running and where. `Welcomed` under `HKCU\Software\topsy`
//! records that it has been said.

use std::time::Duration;

use gpui::{App, Entity};

use crate::autostart::RegString;
use crate::config::Welcome;
use crate::frame::Mode;
use crate::log::LogErr;
use crate::{Island, config, frame, hud, log};

const WELCOMED: RegString<'static> = RegString::new(r"Software\topsy", "Welcomed");
/// Long enough for the launch to settle: the window shaped, the shelf restored, the tray icon up.
const SETTLE: Duration = Duration::from_secs(2);

/// Whether this launch says where the notch is, given whether `welcomed` has been recorded.
fn due(welcome: Welcome, welcomed: &RegString) -> bool {
    match welcome {
        Welcome::FirstRun => welcomed.value().is_none(),
        Welcome::Forced => true,
        Welcome::Never => false,
    }
}

/// Once the launch has settled, show the welcome if it is due. Over a fullscreen app, with the
/// tray already opened or another HUD (an update's) up, it says nothing and records nothing, so
/// the next launch tries again.
pub(crate) fn start(cx: &mut App, island: &Entity<Island>) {
    let welcome = config::get().welcome;
    if !due(welcome, &WELCOMED) {
        return;
    }
    let island = island.downgrade();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SETTLE).await;
        island
            .update(cx, |island, cx| {
                if island.mode == Mode::Tray
                    || island.hud.is_shown()
                    || frame::fullscreen(island.hwnd)
                {
                    log("welcome: not now");
                    return;
                }
                if welcome == Welcome::FirstRun {
                    WELCOMED.set("1").log_err();
                }
                island.update_hud(cx, |hud, mode, cx| hud.show(hud::Event::Welcome, mode, cx));
            })
            .ok();
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autostart::remove_key;

    #[test]
    fn a_first_run_is_due_until_welcomed_is_recorded() {
        let key = format!("Software\\topsy-test-{}-welcome", std::process::id());
        let welcomed = RegString::new(&key, "Welcomed");
        welcomed.remove().unwrap();
        assert!(due(Welcome::FirstRun, &welcomed));
        assert!(!due(Welcome::Never, &welcomed));
        welcomed.set("1").unwrap();
        assert!(!due(Welcome::FirstRun, &welcomed));
        assert!(due(Welcome::Forced, &welcomed));
        welcomed.remove().unwrap();
        assert!(due(Welcome::FirstRun, &welcomed));
        remove_key(&key).unwrap();
    }
}
