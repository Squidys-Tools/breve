//! Pictures of windows kept for when they are minimized. DWM keeps nothing to show of a
//! minimized window (its thumbnail is the folded caption), so each window is read with
//! `PrintWindow` while it can still be seen: as it comes to the front and leaves it, as it starts
//! to minimize, and as the switcher first lists it. The last reading stands in.

use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, HALFTONE, HDC, ReleaseDC, SRCCOPY, SelectObject,
    SetStretchBltMode, StretchBlt,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PW_CLIENTONLY, PrintWindow};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZESTART, GetClientRect, IsHungAppWindow, IsIconic,
    IsWindowVisible, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use crate::log::LogErr;

/// `PrintWindow`'s flag for the window as DWM composes it, which reaches DirectX and browser
/// content that a plain `WM_PRINT` leaves black; not in the bindings.
const PW_RENDERFULLCONTENT: u32 = 2;
/// The widest and tallest a kept picture is, physical pixels: about a card at 200%.
const MOST: (i32, i32) = (480, 300);

/// A window's picture, top-down BGRA rows.
pub struct Snap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

static SNAPS: Mutex<Option<HashMap<usize, Arc<Snap>>>> = Mutex::new(None);
/// The thread that reads windows, while the switcher is on: a read can wait on a slow app, and
/// the hook thread that asks must keep answering the keyboard.
static READER: Mutex<Option<Sender<usize>>> = Mutex::new(None);
/// The window in front, read again when it leaves the front.
static FRONT: Mutex<usize> = Mutex::new(0);

/// The last picture of window `id`, if one was read.
pub fn snap(id: usize) -> Option<Arc<Snap>> {
    let snaps = SNAPS.lock().unwrap_or_else(|e| e.into_inner());
    snaps.as_ref()?.get(&id).cloned()
}

/// Forget the pictures of windows not in `ids`, and read those in it that have none yet, for the
/// next opening. Tells of none: what shows now is DWM's.
pub fn follow(ids: Vec<usize>, _most: (u32, u32)) -> async_channel::Receiver<usize> {
    let unread: Vec<usize> = {
        let mut snaps = SNAPS.lock().unwrap_or_else(|e| e.into_inner());
        let snaps = snaps.get_or_insert_default();
        snaps.retain(|id, _| ids.contains(id));
        ids.into_iter()
            .filter(|id| !snaps.contains_key(id))
            .collect()
    };
    for id in unread {
        ask(id);
    }
    async_channel::bounded(1).1
}

fn ask(id: usize) {
    let reader = READER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(reader) = reader.as_ref() {
        reader.send(id).log_err();
    }
}

/// Watch for windows coming to the front, leaving it or minimizing, on the calling thread, which must pump
/// messages; the hooks end with [`unwatch`].
pub fn watch() -> [Option<HWINEVENTHOOK>; 2] {
    let (asks, asked) = mpsc::channel::<usize>();
    let reader = std::thread::Builder::new()
        .name("breve-switcher-snaps".into())
        .spawn(move || {
            while let Ok(id) = asked.recv() {
                keep(id);
            }
        });
    if reader.log_err().is_some() {
        *READER.lock().unwrap_or_else(|e| e.into_inner()) = Some(asks);
    }
    let hook = |event| {
        // SAFETY: an out-of-context hook, called on this thread's message loop.
        let hook = unsafe {
            SetWinEventHook(
                event,
                event,
                None,
                Some(on_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        (!hook.is_invalid()).then_some(hook)
    };
    [
        hook(EVENT_SYSTEM_FOREGROUND),
        hook(EVENT_SYSTEM_MINIMIZESTART),
    ]
}

pub fn unwatch(hooks: [Option<HWINEVENTHOOK>; 2]) {
    for hook in hooks.into_iter().flatten() {
        // SAFETY: a hook `watch` made on this thread.
        unsafe { UnhookWinEvent(hook) }.ok().log_err();
    }
    *READER.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *SNAPS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 || hwnd.is_invalid() {
        return;
    }
    let id = hwnd.0 as usize;
    if event == EVENT_SYSTEM_FOREGROUND {
        let left = std::mem::replace(&mut *FRONT.lock().unwrap_or_else(|e| e.into_inner()), id);
        if left != 0 && left != id {
            ask(left);
        }
        ask(id);
    } else {
        ask(id);
    }
}

/// Read window `id` and keep the picture, if it can be seen and answers.
fn keep(id: usize) {
    let hwnd = HWND(id as *mut _);
    // SAFETY: plain queries on a handle that may have gone, which then answer no.
    let readable = unsafe {
        IsWindowVisible(hwnd).as_bool()
            && !IsIconic(hwnd).as_bool()
            && !IsHungAppWindow(hwnd).as_bool()
    };
    if !readable {
        return;
    }
    // SAFETY: GDI objects made, used and freed here.
    if let Some(snap) = unsafe { read(hwnd) } {
        let mut snaps = SNAPS.lock().unwrap_or_else(|e| e.into_inner());
        snaps.get_or_insert_default().insert(id, Arc::new(snap));
    }
}

/// The window's client area as DWM composes it, shrunk to fit [`MOST`].
unsafe fn read(hwnd: HWND) -> Option<Snap> {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) }.ok()?;
    let (width, height) = (client.right, client.bottom);
    if width <= 0 || height <= 0 {
        return None;
    }
    let shrink = (MOST.0 as f32 / width as f32)
        .min(MOST.1 as f32 / height as f32)
        .min(1.0);
    let small = (
        ((width as f32 * shrink).round() as i32).max(1),
        ((height as f32 * shrink).round() as i32).max(1),
    );
    unsafe {
        let screen = GetDC(None);
        let full = Canvas::new(screen, (width, height));
        let fitted = Canvas::new(screen, small);
        let pixels = match (&full, &fitted) {
            (Some(full), Some(fitted)) => {
                let flags = PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT);
                let printed = PrintWindow(hwnd, full.dc, flags).as_bool();
                SetStretchBltMode(fitted.dc, HALFTONE);
                let shrunk = StretchBlt(
                    fitted.dc,
                    0,
                    0,
                    small.0,
                    small.1,
                    Some(full.dc),
                    0,
                    0,
                    width,
                    height,
                    SRCCOPY,
                )
                .as_bool();
                (printed && shrunk).then(|| fitted.pixels())
            }
            _ => None,
        };
        for canvas in [full, fitted].into_iter().flatten() {
            canvas.free();
        }
        ReleaseDC(None, screen);
        let mut bgra = pixels?;
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel[3] = 0xff;
        }
        Some(Snap {
            width: small.0 as u32,
            height: small.1 as u32,
            bgra,
        })
    }
}

/// A memory DC holding a top-down 32-bit DIB.
struct Canvas {
    dc: HDC,
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
    old: windows::Win32::Graphics::Gdi::HGDIOBJ,
    bits: *const u8,
    size: (i32, i32),
}

impl Canvas {
    unsafe fn new(screen: HDC, size: (i32, i32)) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(Some(screen));
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                DeleteDC(dc).ok().log_err();
                return None;
            };
            let old = SelectObject(dc, bitmap.into());
            Some(Self {
                dc,
                bitmap,
                old,
                bits: bits as *const u8,
                size,
            })
        }
    }

    unsafe fn pixels(&self) -> Vec<u8> {
        let len = (self.size.0 * self.size.1 * 4) as usize;
        unsafe { std::slice::from_raw_parts(self.bits, len) }.to_vec()
    }

    unsafe fn free(self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap.into()).ok().log_err();
            DeleteDC(self.dc).ok().log_err();
        }
    }
}
