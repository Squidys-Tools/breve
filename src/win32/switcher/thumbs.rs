//! Live thumbnails: DWM draws each window's picture into the switcher's own window, at a
//! rectangle of its client area, kept up to date with no work of breve's. Unregistered when
//! the switcher closes (or drops this).

use std::collections::HashMap;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
    DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DwmQueryThumbnailSourceSize,
    DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows::core::BOOL;

use crate::log::LogErr;
use model::float::Rect;

/// The thumbnails drawn into one window.
pub struct Thumbs {
    into: HWND,
    /// Each window's registration, by its id.
    live: HashMap<usize, isize>,
}

impl Thumbs {
    pub fn new(into: HWND) -> Self {
        Self {
            into,
            live: HashMap::new(),
        }
    }

    fn handle(&mut self, id: usize) -> Option<isize> {
        if let Some(&handle) = self.live.get(&id) {
            return Some(handle);
        }
        // SAFETY: both are top-level windows; DWM refuses anything else.
        let handle = unsafe { DwmRegisterThumbnail(self.into, HWND(id as *mut _)) }.ok()?;
        self.live.insert(id, handle);
        Some(handle)
    }

    /// Window `id`'s size as its thumbnail would show it, physical pixels.
    pub fn source_size(&mut self, id: usize) -> Option<(i32, i32)> {
        let handle = self.handle(id)?;
        // SAFETY: a registration of ours.
        let size = unsafe { DwmQueryThumbnailSourceSize(handle) }.ok()?;
        Some((size.cx, size.cy))
    }

    /// Draw window `id` at `at`, in the window's client area (physical pixels), `opacity`
    /// opaque.
    pub fn show(&mut self, id: usize, at: Rect, opacity: u8) {
        self.set(id, Some(at), opacity);
    }

    pub fn hide(&mut self, id: usize) {
        self.set(id, None, 0);
    }

    fn set(&mut self, id: usize, at: Option<Rect>, opacity: u8) {
        let Some(handle) = self.handle(id) else {
            return;
        };
        let (rect, visible) = match at {
            Some(at) => (
                RECT {
                    left: at.left,
                    top: at.top,
                    right: at.right,
                    bottom: at.bottom,
                },
                true,
            ),
            None => (RECT::default(), false),
        };
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_VISIBLE
                | DWM_TNP_OPACITY
                | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: rect,
            opacity,
            fVisible: BOOL::from(visible),
            fSourceClientAreaOnly: BOOL(0),
            ..Default::default()
        };
        // SAFETY: a registration of ours, and properties that outlive the call.
        unsafe { DwmUpdateThumbnailProperties(handle, &properties) }.log_err();
    }

    /// Stop drawing window `id`.
    pub fn forget(&mut self, id: usize) {
        if let Some(handle) = self.live.remove(&id) {
            // SAFETY: a registration of ours, used no more.
            unsafe { DwmUnregisterThumbnail(handle) }.log_err();
        }
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        for (_, handle) in self.live.drain() {
            // SAFETY: registrations of ours, used no more.
            unsafe { DwmUnregisterThumbnail(handle) }.log_err();
        }
    }
}
