//! Placing and shaping breve's windows. On Wayland each is a layer surface: the compositor places
//! it from its anchor, so a move only resizes, and a clip is the surface's input region. On X11
//! (`x11`) each is override-redirect, and breve moves and shapes it itself.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::ptr::NonNull;

use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui::popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions};
use gpui::{
    AnyWindowHandle, App, AsyncApp, Bounds, Pixels, Point, Window, WindowKind, point, px, size,
};
use model::float::Rect;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};

use super::hook::HookEvent;
use super::{HWND, x11};
use crate::log::LogErr;

thread_local! {
    // Win32 changes a window by its handle from anywhere; GPUI only through the app, which
    // these calls don't carry. Both live on the UI thread.
    static APP: OnceCell<AsyncApp> = const { OnceCell::new() };
    static WINDOWS: RefCell<HashMap<HWND, AnyWindowHandle>> = RefCell::new(HashMap::new());
    // Wayland never says where the pointer is, only which surface it is over.
    static HOVERED: RefCell<HashSet<HWND>> = RefCell::new(HashSet::new());
    // The primary display's work area, logical, and the scale breve's windows last drew at.
    static WORK: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    // The island, which a menu is a popup of, and its width, logical. It is the one hanging
    // window that never takes the keyboard, and opens alone before any other.
    static ISLAND_NEXT: Cell<bool> = const { Cell::new(false) };
    static ISLAND: Cell<Option<(HWND, AnyWindowHandle)>> = const { Cell::new(None) };
    static ISLAND_WIDTH: Cell<f32> = const { Cell::new(0.0) };
    /// Whether the pointer (or a drag) was last seen on the folded island's top row.
    static AT_EDGE: Cell<bool> = const { Cell::new(false) };
    /// GPUI's `wl_display`, once a window on Wayland has been seen.
    static DISPLAY: Cell<Option<NonNull<c_void>>> = const { Cell::new(None) };
}

/// Lets the calls below reach GPUI's windows.
pub fn attach(cx: &App) {
    APP.with(|app| {
        app.get_or_init(|| cx.to_async());
    });
    remember_display(cx);
    if !x11::on() {
        super::toplevels::watch();
    }
}

/// Wayland names no primary display; the first output stands in. Read again as windows change,
/// since outputs arrive after startup.
fn remember_display(cx: &App) {
    if let Some(display) = cx.displays().first() {
        WORK.set(Some(display.visible_bounds()));
    }
}

pub fn hwnd_of(window: &Window) -> Option<HWND> {
    let hwnd = match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Wayland(h) => HWND(h.surface.as_ptr()),
        RawWindowHandle::Xlib(h) => HWND(h.window as *mut c_void),
        RawWindowHandle::Xcb(h) => HWND(h.window.get() as usize as *mut c_void),
        _ => return None,
    };
    WINDOWS.with_borrow_mut(|windows| windows.insert(hwnd, window.window_handle()));
    if let Ok(display) = HasDisplayHandle::display_handle(window)
        && let RawDisplayHandle::Wayland(display) = display.as_raw()
    {
        DISPLAY.set(Some(display.display));
    }
    SCALE.set(window.scale_factor());
    if ISLAND_NEXT.take() {
        ISLAND.set(Some((hwnd, window.window_handle())));
        ISLAND_WIDTH.set(window.bounds().size.width.into());
    }
    Some(hwnd)
}

/// How a window of breve's is made: on Wayland a layer surface over everything that never takes
/// the keyboard. `hanging` ones are centred on the top edge by the compositor; the rest sit `at`
/// from the top left. A window that `activates` (a menu, a palette) is a popup of the island
/// instead, with a grab, so a click outside dismisses it as a menu's would. Elsewhere, a plain
/// popup.
pub fn window_kind(hanging: bool, at: Point<Pixels>, activates: bool) -> WindowKind {
    if hanging && !activates {
        ISLAND_NEXT.set(true);
    }
    if x11::on() {
        return WindowKind::PopUp;
    }
    if activates
        && !hanging
        && let Some((_, island)) = ISLAND.get()
        && let Some(work) = WORK.get()
    {
        let width = ISLAND_WIDTH.get();
        let left = work.origin.x + (work.size.width - px(width)) / 2.0;
        let corner = point(at.x - left, at.y - work.origin.y);
        return WindowKind::AnchoredPopup(PopupOptions {
            parent: island,
            anchor_rect: Bounds::new(corner, size(px(1.0), px(1.0))),
            anchor: PopupAnchor::TopLeft,
            gravity: PopupGravity::BottomRight,
            constraint_adjustment: PopupConstraintAdjustment::SLIDE_X
                | PopupConstraintAdjustment::SLIDE_Y,
            offset: point(px(0.0), px(0.0)),
            grab: true,
        });
    }
    WindowKind::LayerShell(LayerShellOptions {
        namespace: "breve".into(),
        layer: Layer::Overlay,
        anchor: if hanging {
            Anchor::TOP
        } else {
            Anchor::TOP | Anchor::LEFT
        },
        margin: (!hanging).then_some((at.y, px(0.0), px(0.0), at.x)),
        keyboard_interactivity: if activates {
            KeyboardInteractivity::OnDemand
        } else {
            KeyboardInteractivity::None
        },
        ..Default::default()
    })
}

/// Runs `change` on `hwnd`'s window on a later turn, so it never re-enters GPUI mid-update.
fn later(hwnd: HWND, change: impl FnOnce(&mut Window, &mut App) + 'static) {
    let Some(handle) = WINDOWS.with_borrow(|windows| windows.get(&hwnd).copied()) else {
        return;
    };
    APP.with(|app| {
        let Some(app) = app.get() else {
            return;
        };
        let cx = app.clone();
        app.foreground_executor()
            .spawn(async move {
                cx.update(|cx| {
                    remember_display(cx);
                    handle
                        .update(cx, |_, window, cx| change(window, cx))
                        .log_err()
                });
            })
            .detach();
    });
}

/// What part of a window takes drawing and clicks.
#[expect(
    dead_code,
    reason = "an input region is rectangles; the rounding and ears are drawn see-through"
)]
pub enum Clip {
    Nothing,
    Everything,
    Rounded {
        width: i32,
        height: i32,
        radius: i32,
    },
    Column {
        width: i32,
        height: i32,
        tops: Vec<i32>,
        radius: i32,
    },
    Notch {
        width: i32,
        height: i32,
        ear_slot: i32,
        ear: i32,
        radius: i32,
        capsule: Option<Capsule>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capsule {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// The pointer, the work area of its monitor and that monitor's scale. Wayland doesn't tell an
/// app where the pointer is outside its own windows, so it stands at the notch: the top centre
/// of the primary display.
pub fn cursor_monitor() -> Option<((i32, i32), Rect, f32)> {
    let (work, scale) = monitor_at((0, 0))?;
    Some((((work.left + work.right) / 2, work.top), work, scale))
}

/// The primary display: breve's surfaces open on the output the compositor picks for them.
pub fn monitor_at(_at: (i32, i32)) -> Option<(Rect, f32)> {
    let bounds = WORK.get()?;
    let scale = SCALE.get();
    let physical = |v: Pixels| (f32::from(v) * scale).round() as i32;
    let work = Rect {
        left: physical(bounds.origin.x),
        top: physical(bounds.origin.y),
        right: physical(bounds.origin.x + bounds.size.width),
        bottom: physical(bounds.origin.y + bounds.size.height),
    };
    Some((work, scale))
}

/// Every output GPUI knows, as the compositor names them, with its area in physical pixels and the
/// scale breve's windows last drew at.
pub fn all_displays(cx: &App) -> Vec<(Option<gpui::DisplayId>, Rect, f32)> {
    let scale = SCALE.get();
    let physical = |v: Pixels| (f32::from(v) * scale).round() as i32;
    (cx.displays().into_iter())
        .map(|display| {
            let bounds = display.bounds();
            let area = Rect {
                left: physical(bounds.origin.x),
                top: physical(bounds.origin.y),
                right: physical(bounds.origin.x + bounds.size.width),
                bottom: physical(bounds.origin.y + bounds.size.height),
            };
            (Some(display.id()), area, scale)
        })
        .collect()
}

/// How a window that covers a whole output is made: a layer surface over everything, panels
/// included, that takes the keyboard from every other app for as long as it is up if `keyboard`.
/// Without a layer shell, a plain popup.
pub fn veil_kind(keyboard: bool) -> WindowKind {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return WindowKind::PopUp;
    }
    WindowKind::LayerShell(LayerShellOptions {
        namespace: "breve-veil".into(),
        layer: Layer::Overlay,
        anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
        // -1: reach the edges whatever other surfaces have claimed.
        exclusive_zone: Some(px(-1.0)),
        keyboard_interactivity: if keyboard {
            KeyboardInteractivity::Exclusive
        } else {
            KeyboardInteractivity::None
        },
        ..Default::default()
    })
}

/// A panel in the middle of the screen (the window switcher), which never takes the keyboard. With
/// no anchor the compositor centres it, and keeps it centred as it grows.
pub fn panel_kind(at: Point<Pixels>) -> WindowKind {
    if x11::on() {
        return window_kind(false, at, false);
    }
    WindowKind::LayerShell(LayerShellOptions {
        namespace: "breve".into(),
        layer: Layer::Overlay,
        anchor: Anchor::empty(),
        keyboard_interactivity: KeyboardInteractivity::None,
        ..Default::default()
    })
}

/// The compositor sizes a veil to its output: nothing to place.
pub fn place_veil(_hwnd: HWND, _area: Rect, _focus: bool) {}

/// Whether the app in front is fullscreen: on the island's display on X11, on any on Wayland.
pub fn fullscreen_over(_island: HWND) -> bool {
    if x11::on() {
        return monitor_at((0, 0)).is_some_and(|(work, _)| x11::fullscreen_over(work));
    }
    super::toplevels::fullscreen()
}

pub fn apply_overlay_styles(_hwnd: HWND) {}

/// A window that takes typing gets the keyboard once it is on screen.
pub fn apply_focus_styles(hwnd: HWND) {
    if x11::on() {
        later(hwnd, move |_, _| x11::focus(xid(hwnd)));
    }
}

pub fn set_acrylic(_hwnd: HWND, _tint: Option<u32>) {}

pub fn round_corners(_hwnd: HWND) {}

/// On Wayland the compositor centres a top-anchored surface itself, so any point does; on X11
/// it is the primary display's top centre.
pub fn monitor_top_center(_hwnd: HWND) -> Option<(i32, i32)> {
    if !x11::on() {
        return Some((0, 0));
    }
    let (work, _) = monitor_at((0, 0))?;
    Some(((work.left + work.right) / 2, work.top))
}

/// Resizes to `w` by `h` physical pixels. On Wayland where it sits is the compositor's (see
/// [`window_kind`]); on X11 it moves to `x`, `y`.
pub fn move_window(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, raise: bool) {
    later(hwnd, move |window, cx| {
        let scale = window.scale_factor();
        let width = w as f32 / scale;
        if is_island(hwnd) {
            ISLAND_WIDTH.set(width);
        }
        window.resize(size(px(width), px(h as f32 / scale)));
        if x11::on() {
            x11::place(xid(hwnd), x, y, raise);
        } else {
            // A layer surface takes its new size at once (vendor/gpui_platform_linux) and can't
            // tell GPUI from inside this update.
            window.bounds_changed(cx);
        }
    });
}

fn xid(hwnd: HWND) -> u32 {
    hwnd.0 as usize as u32
}

/// Every layer surface is on the overlay layer already, and every X11 window of breve's is
/// override-redirect, above the managed ones.
pub fn move_window_under(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, _above: HWND) {
    move_window(hwnd, x, y, w, h, false);
}

/// The clip's shape as the window's input region, in rectangles: the notch's ears and rounded
/// corners are drawn see-through by GPUI, so only clicks need cutting.
pub fn set_clip(hwnd: HWND, clip: Clip) {
    let region = input_region(hwnd, clip);
    later(hwnd, move |window, _| {
        if x11::on() {
            return x11::set_input(xid(hwnd), region.as_deref());
        }
        let scale = window.scale_factor();
        let logical = |v: i32| px(v as f32 / scale);
        let rects = region.map(|region| {
            (region.into_iter())
                .map(|(left, top, width, height)| {
                    Bounds::new(
                        point(logical(left), logical(top)),
                        size(logical(width), logical(height)),
                    )
                })
                .collect::<Vec<_>>()
        });
        window.set_input_region(rects.as_deref());
    });
}

/// The clip's input region, physical (left, top, width, height); `None` is the whole window.
fn input_region(hwnd: HWND, clip: Clip) -> Option<Vec<(i32, i32, i32, i32)>> {
    match clip {
        // The folded island keeps its row at the top of the screen to catch the pointer.
        Clip::Nothing if is_island(hwnd) => None,
        Clip::Nothing => Some(Vec::new()),
        Clip::Everything => None,
        Clip::Rounded { width, height, .. } | Clip::Column { width, height, .. } => {
            Some(vec![(0, 0, width, height)])
        }
        Clip::Notch {
            width,
            height,
            ear_slot,
            capsule,
            ..
        } => {
            let mut region = vec![(ear_slot, 0, width - 2 * ear_slot, height)];
            if let Some(capsule) = capsule {
                region.push((capsule.left, capsule.top, capsule.width, capsule.height));
            }
            Some(region)
        }
    }
}

pub fn cursor_over(hwnd: HWND) -> bool {
    HOVERED.with_borrow(|hovered| hovered.contains(&hwnd))
}

/// Whether the pointer is over `hwnd`'s input region, as its last paint saw it.
pub fn note_hover(hwnd: HWND, hovered: bool) {
    HOVERED.with_borrow_mut(|set| {
        if hovered {
            set.insert(hwnd);
        } else {
            set.remove(&hwnd);
        }
    });
}

/// The folded island's paint saw the pointer, or a drag, arrive on its row or leave it: the
/// top edge, as the Windows hook reports it.
pub fn note_edge(hwnd: HWND, at_edge: bool, pressed: bool) {
    if is_island(hwnd) && AT_EDGE.replace(at_edge) != at_edge {
        super::hook::send(HookEvent::Edge { at_edge, pressed });
    }
}

/// GPUI's Wayland display, for a surface of breve's own beside its windows.
pub(crate) fn wayland_display() -> Option<NonNull<c_void>> {
    DISPLAY.get()
}

pub(crate) fn is_island(hwnd: HWND) -> bool {
    ISLAND.get().is_some_and(|(island, _)| island == hwnd)
}

pub fn window_rect(_hwnd: HWND) -> Option<Rect> {
    None
}

pub fn set_visible(_hwnd: HWND, _visible: bool) {}

/// Wayland keeps which window is in front to itself; X11 says which has the keyboard.
pub fn foreground_window() -> HWND {
    if !x11::on() {
        return HWND::default();
    }
    HWND(x11::focused() as usize as *mut c_void)
}

/// Give the keyboard back to the window that had it before a palette took it (X11 only).
pub fn restore_foreground(previous: HWND) {
    if x11::on() && !previous.0.is_null() {
        x11::focus(xid(previous));
    }
}
