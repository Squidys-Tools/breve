//! The compositor's own blur behind a window (`ext-background-effect`): live, in any region, as
//! Windows' compositor glass is. KDE, GNOME, Hyprland, niri and COSMIC have it; how strong it is
//! is theirs to say.

use std::rc::Rc;

use model::float::Rect;
use model::glass::rows;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;

use super::Outline;
use super::link::Link;
use crate::os::HWND;

pub(super) struct Blur {
    link: Rc<Link>,
    effect: ExtBackgroundEffectSurfaceV1,
    /// Kept so the effect never outlives it.
    _surface: WlSurface,
    /// The window's glass and the capsule's, in the surface's own logical pixels.
    body: Vec<Rect>,
    capsule: Vec<Rect>,
}

impl Blur {
    pub fn new(link: Rc<Link>, hwnd: HWND) -> Option<Self> {
        if !link.blurs() {
            return None;
        }
        let surface = link.surface(hwnd)?;
        Some(Self {
            effect: link.effect(&surface)?,
            _surface: surface,
            link,
            body: Vec::new(),
            capsule: Vec::new(),
        })
    }

    pub fn works(&self) -> bool {
        self.link.blurs()
    }

    pub fn set_body(&mut self, outline: Outline, scale: f32) {
        let body = region(outline, scale);
        if body != self.body {
            self.body = body;
            self.apply();
        }
    }

    pub fn set_capsule(&mut self, outline: Outline, scale: f32) {
        let capsule = region(outline, scale);
        if capsule != self.capsule {
            self.capsule = capsule;
            self.apply();
        }
    }

    /// Takes effect with the window's next frame, so with the size it is for.
    fn apply(&self) {
        if self.body.is_empty() && self.capsule.is_empty() {
            self.effect.set_blur_region(None);
        } else {
            let region = (self.link.compositor).create_region(&self.link.handle, ());
            for row in self.body.iter().chain(&self.capsule) {
                region.add(
                    row.left,
                    row.top,
                    row.right - row.left,
                    row.bottom - row.top,
                );
            }
            self.effect.set_blur_region(Some(&region));
            region.destroy();
        }
        self.link.flush();
    }
}

impl Drop for Blur {
    fn drop(&mut self) {
        self.effect.destroy();
        self.link.flush();
    }
}

fn region(outline: Outline, scale: f32) -> Vec<Rect> {
    let logical = |v: f32| v / scale;
    rows(
        (logical(outline.x), logical(outline.y)),
        (logical(outline.width), logical(outline.height)),
        logical(outline.radius),
    )
}
