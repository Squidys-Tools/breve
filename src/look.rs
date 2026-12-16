//! The "Black notch" and "Live glass" settings: values under `HKCU\Software\breve`, absent for
//! the default glass.

use crate::autostart::RegString;
use crate::config::Lens;

const LOOK: RegString<'static> = RegString::new(r"Software\breve", "Look");
const LENS: RegString<'static> = RegString::new(r"Software\breve", "Lens");

pub fn is_black() -> bool {
    LOOK.value().as_deref() == Some("black")
}

pub fn set_black(black: bool) -> crate::os::Result<()> {
    if black {
        LOOK.set("black")
    } else {
        LOOK.remove()
    }
}

/// Whether the open notch's lens glass follows the screen, rather than reading it once as the
/// notch opens.
pub fn is_live_lens() -> bool {
    LENS.value().as_deref() == Some("live")
}

/// The lens glass `BREVE_LENS` and the *Live glass* setting ask for: none, or whether it
/// follows the screen.
pub fn lens() -> Option<bool> {
    match crate::config::get().lens {
        Lens::Off => None,
        Lens::Snapshot => Some(false),
        Lens::Live => Some(true),
        Lens::Setting => Some(is_live_lens()),
    }
}

pub fn set_live_lens(live: bool) -> crate::os::Result<()> {
    if live {
        LENS.set("live")
    } else {
        LENS.remove()
    }
}
