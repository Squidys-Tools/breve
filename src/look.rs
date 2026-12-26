//! The "Black notch", "Live glass" and "Glass" settings: values under `HKCU\Software\breve`,
//! absent for the default glass.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::autostart::RegString;
use crate::config::Lens;
use gpui_glass::Blur;
use model::glass::Material;

const LOOK: RegString<'static> = RegString::new(r"Software\breve", "Look");
const LENS: RegString<'static> = RegString::new(r"Software\breve", "Lens");
const GLASS: RegString<'static> = RegString::new(r"Software\breve", "Glass");

/// The *Glass* setting as last read or set: every pane reads it as it reshapes, so it is cached
/// rather than read from the registry on each frame of a spring.
static FROSTED: AtomicBool = AtomicBool::new(false);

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

/// Read the *Glass* setting into the cache [`material`] answers from. Once, at startup.
pub fn load_material() {
    FROSTED.store(
        GLASS.value().as_deref() == Some("frosted"),
        Ordering::Relaxed,
    );
    blur();
}

/// Have the glass behind every window blur as [`material`] does.
fn blur() {
    let material = material();
    gpui_glass::set_blur(Blur {
        window: material.lens_blur(false),
        panel: material.lens_blur(true),
        capsule: material.capsule_blur(),
    });
}

/// The glass every window is drawn with.
pub fn material() -> Material {
    match FROSTED.load(Ordering::Relaxed) {
        true => Material::Frosted,
        false => Material::Clear,
    }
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
    FROSTED.store(frosted, Ordering::Relaxed);
    blur();
    Ok(())
}
