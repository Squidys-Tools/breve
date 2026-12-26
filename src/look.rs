//! The "Black notch", "Live glass" and "Glass" settings: values under `HKCU\Software\breve`,
//! absent for the default glass.

use crate::autostart::RegString;
use crate::config::Lens;
use gpui::rgba;
use gpui_glass::{Look, set_look};

const LOOK: RegString<'static> = RegString::new(r"Software\breve", "Look");
const LENS: RegString<'static> = RegString::new(r"Software\breve", "Lens");
const GLASS: RegString<'static> = RegString::new(r"Software\breve", "Glass");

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

/// Give every glass the look the *Glass* setting asks for. Once, at startup.
pub fn load_glass() {
    set_look(glass(is_frosted()));
}

fn glass(frosted: bool) -> Look {
    match frosted {
        true => Look::FROSTED,
        false => Look::CLEAR,
    }
}

/// A tint (0xRRGGBBAA) over glass, as dense as the glass has it.
pub fn tint(fill: u32) -> u32 {
    let alpha = gpui_glass::look().tint(rgba(fill)).a * 255.0;
    (fill & 0xffffff00) | alpha.round() as u32
}

pub fn is_frosted() -> bool {
    GLASS.value().as_deref() == Some("frosted")
}

pub fn set_frosted(frosted: bool) -> crate::os::Result<()> {
    if frosted {
        GLASS.set("frosted")?;
    } else {
        GLASS.remove()?;
    }
    set_look(glass(frosted));
    Ok(())
}
