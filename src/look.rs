//! The "Black notch", "Live glass", "Glass" and "Glass style" settings: values under
//! `HKCU\Software\breve`, absent for the default glass.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::autostart::RegString;
use crate::config::Lens;
use model::glass::{Material, Recipe, Style};

const LOOK: RegString<'static> = RegString::new(r"Software\breve", "Look");
const LENS: RegString<'static> = RegString::new(r"Software\breve", "Lens");
const GLASS: RegString<'static> = RegString::new(r"Software\breve", "Glass");
const STYLE: RegString<'static> = RegString::new(r"Software\breve", "GlassStyle");

/// The *Glass* setting as last read or set: every pane reads it as it reshapes, so it is cached
/// rather than read from the registry on each frame of a spring.
static FROSTED: AtomicBool = AtomicBool::new(false);
/// The *Glass style* setting as last read or set, as its place in [`Style::ALL`]; cached for
/// the same reason.
static STYLE_AT: AtomicUsize = AtomicUsize::new(0);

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

/// Read the *Glass* and *Glass style* settings into the caches [`material`] and [`style`]
/// answer from. Once, at startup.
pub fn load_material() {
    FROSTED.store(
        GLASS.value().as_deref() == Some("frosted"),
        Ordering::Relaxed,
    );
    cache_style(saved_style());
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
    Ok(())
}

/// The *Glass style* setting, as saved.
fn saved_style() -> Style {
    STYLE
        .value()
        .and_then(|id| Style::from_id(&id))
        .unwrap_or_default()
}

/// The look every glass is drawn in: `BREVE_GLASS_STYLE`'s, else the setting's.
pub fn style() -> Style {
    crate::config::get().glass_style.unwrap_or_else(|| {
        Style::ALL
            .get(STYLE_AT.load(Ordering::Relaxed))
            .copied()
            .unwrap_or_default()
    })
}

pub fn recipe() -> Recipe {
    style().recipe()
}

pub fn set_style(style: Style) -> crate::os::Result<()> {
    if style == Style::default() {
        STYLE.remove()?;
    } else {
        STYLE.set(style.id())?;
    }
    cache_style(style);
    Ok(())
}

fn cache_style(style: Style) {
    let at = Style::ALL.iter().position(|each| *each == style);
    STYLE_AT.store(at.unwrap_or(0), Ordering::Relaxed);
}
