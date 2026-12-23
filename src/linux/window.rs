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
use gpui_platform_linux::{layer_keyboard, layer_move};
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
    // Each display's work area, logical, the primary one first, and the scale breve's windows
    // last drew at.
    static WORK: RefCell<Vec<Bounds<Pixels>>> = const { RefCell::new(Vec::new()) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    // The island and its width, logical. It is the one hanging
    // window that never takes the keyboard, and opens alone before any other.
    static ISLAND_NEXT: Cell<bool> = const { Cell::new(false) };
    static ISLAND: Cell<Option<(HWND, AnyWindowHandle)>> = const { Cell::new(None) };
    static ISLAND_WIDTH: Cell<f32> = const { Cell::new(0.0) };
    /// The size each window was last given, physical: a layer surface's own is whole logical pixels.
    static SIZES: RefCell<HashMap<HWND, (i32, i32)>> = RefCell::new(HashMap::new());
    /// The window [`take_keyboard`] was last asked for.
    static TYPING: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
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
    super::menu::listen(cx);
    if !x11::on() {
        super::toplevels::watch();
    }
}

/// Wayland names no primary display; the first output stands in. Read again as windows change,
/// since outputs arrive after startup.
fn remember_display(cx: &App) {
    let displays = cx.displays();
    if !displays.is_empty() {
        WORK.set((displays.iter().map(|display| display.visible_bounds())).collect());
    }
}

/// That of [`work_area`]: a layer surface is placed from its output's top left.
pub(super) fn work_origin() -> Point<Pixels> {
    work_area().map(|work| work.origin).unwrap_or_default()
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

/// The window a menu is a popup of, and its top left: the one of breve's under the pointer, where
/// a right click was, or else the island.
fn popup_parent() -> Option<(AnyWindowHandle, Point<Pixels>)> {
    let clicked = layer_move::under_pointer().and_then(|surface| {
        let handle = WINDOWS.with_borrow(|windows| windows.get(&HWND(surface)).copied())?;
        Some((handle, layer_move::bounds(surface)?.origin + work_origin()))
    });
    clicked.or_else(|| {
        let (_, island) = ISLAND.get()?;
        let work = work_area()?;
        let left = (work.size.width - px(ISLAND_WIDTH.get())) / 2.0;
        Some((island, work.origin + point(left, px(0.0))))
    })
}

/// How a window of breve's is made: on Wayland a layer surface over everything that never takes
/// the keyboard. `hanging` ones are centred on the top edge by the compositor; the rest sit `at`
/// from the top left. A window that `activates` (a menu, a palette) is a popup of [`popup_parent`]
/// instead, with a grab, so a click outside dismisses it as a menu's would. Elsewhere, a plain
/// popup.
pub fn window_kind(hanging: bool, at: Point<Pixels>, activates: bool) -> WindowKind {
    if hanging && !activates {
        ISLAND_NEXT.set(true);
    }
    if x11::on() {
        return WindowKind::PopUp;
    }
    if activates {
        super::escape::step_aside();
    }
    if activates
        && !hanging
        && let Some((parent, corner)) = popup_parent()
    {
        return WindowKind::AnchoredPopup(PopupOptions {
            parent,
            // GPUI keeps the anchor inside the parent, which folded is a pixel high; the offset
            // reaches past it.
            anchor_rect: Bounds::new(Point::default(), size(px(1.0), px(1.0))),
            anchor: PopupAnchor::TopLeft,
            gravity: PopupGravity::BottomRight,
            constraint_adjustment: PopupConstraintAdjustment::SLIDE_X
                | PopupConstraintAdjustment::SLIDE_Y,
            offset: at - corner,
            grab: true,
        });
    }
    let at = at - work_origin();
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
pub(crate) fn later(hwnd: HWND, change: impl FnOnce(&mut Window, &mut App) + 'static) {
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

/// The pointer, the work area of its monitor and that monitor's scale. Wayland doesn't tell an
/// app where the pointer is outside its own windows, so there it stands at the notch: the top
/// centre of the primary display.
pub fn cursor_monitor() -> Option<((i32, i32), Rect, f32)> {
    monitor_under(None)
}

/// As [`cursor_monitor`], for a pointer [`pointer::locate`](super::pointer::locate) found.
pub fn monitor_under(found: Option<Point<Pixels>>) -> Option<((i32, i32), Rect, f32)> {
    let at = if x11::on() {
        x11::pointer()
    } else {
        found.or_else(layer_move::pointer).map(|at| {
            let at = at + work_origin();
            (physical(at.x), physical(at.y))
        })
    };
    let Some(at) = at else {
        let (work, scale) = primary_monitor()?;
        return Some((((work.left + work.right) / 2, work.top), work, scale));
    };
    let (work, scale) = monitor_at(at)?;
    Some((at, work, scale))
}

/// The display `at` is on, on X11. A layer surface stays on the output the compositor picked for
/// it and is placed from that output's corner, so on Wayland it is always the primary one.
pub fn monitor_at(at: (i32, i32)) -> Option<(Rect, f32)> {
    let on = x11::on().then(|| {
        WORK.with_borrow(|work| {
            (work.iter().copied().map(physical_rect)).find(|area| {
                (area.left..area.right).contains(&at.0) && (area.top..area.bottom).contains(&at.1)
            })
        })
    });
    match on.flatten() {
        Some(area) => Some((area, scale())),
        None => primary_monitor(),
    }
}

/// The display the notch hangs on.
pub(crate) fn primary_monitor() -> Option<(Rect, f32)> {
    Some((physical_rect(work_area()?), scale()))
}

/// That display's work area, logical. On Wayland it is the island's own output, whose real size
/// GPUI's displays, which know whole scales only, don't give.
fn work_area() -> Option<Bounds<Pixels>> {
    match island_output() {
        Some((output, _)) => Some(output),
        None => WORK.with_borrow(|work| work.first().copied()),
    }
}

fn island_output() -> Option<(Bounds<Pixels>, f32)> {
    let (island, _) = ISLAND.get()?;
    if x11::on() {
        return None;
    }
    layer_move::output(island.0)
}

/// The scale breve's windows draw at. Wayland tells a window its own only once it is on screen.
pub(super) fn scale() -> f32 {
    island_output().map_or(SCALE.get(), |(_, scale)| scale)
}

fn physical(v: Pixels) -> i32 {
    (f32::from(v) * scale()).round() as i32
}

pub(super) fn physical_rect(bounds: Bounds<Pixels>) -> Rect {
    Rect {
        left: physical(bounds.origin.x),
        top: physical(bounds.origin.y),
        right: physical(bounds.origin.x + bounds.size.width),
        bottom: physical(bounds.origin.y + bounds.size.height),
    }
}

/// Whether the app in front is fullscreen: on the island's display on X11, on any on Wayland.
pub fn fullscreen_over(_island: HWND) -> bool {
    if x11::on() {
        return primary_monitor().is_some_and(|(work, _)| x11::fullscreen_over(work));
    }
    super::toplevels::fullscreen()
}

pub fn apply_overlay_styles(_hwnd: HWND) {}

/// A window that takes typing gets the keyboard once it is on screen.
pub fn apply_focus_styles(hwnd: HWND) {
    if x11::on() {
        super::escape::note_own(xid(hwnd));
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
    let (work, _) = primary_monitor()?;
    Some(((work.left + work.right) / 2, work.top))
}

/// Resizes to `w` by `h` physical pixels and moves to `x`, `y`. On Wayland a hanging or centred
/// window's place is the compositor's (see [`window_kind`]), so there it only resizes.
pub fn move_window(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, raise: bool) {
    later(hwnd, move |window, cx| {
        let scale = window.scale_factor();
        // A layer surface is a whole logical pixel at least.
        let least = if x11::on() { 0.0 } else { 1.0 };
        let (width, height) = ((w as f32 / scale).max(least), (h as f32 / scale).max(least));
        if is_island(hwnd) {
            ISLAND_WIDTH.set(width);
        }
        window.resize(size(px(width), px(height)));
        if x11::on() {
            x11::place(xid(hwnd), x, y, raise);
        } else {
            SIZES.with_borrow_mut(|sizes| sizes.insert(hwnd, (w, h)));
            let origin = point(px(x as f32 / scale), px(y as f32 / scale)) - work_origin();
            layer_move::place(hwnd.0, origin);
            // A layer surface takes its new size at once (docs/internals/gpui-fork.md) and can't
            // tell GPUI from inside this update.
            window.bounds_changed(cx);
        }
    });
}

pub(super) fn xid(hwnd: HWND) -> u32 {
    hwnd.0 as usize as u32
}

/// Every layer surface is on the overlay layer already, and every X11 window of breve's is
/// override-redirect, above the managed ones.
pub fn move_window_under(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, _above: HWND) {
    move_window(hwnd, x, y, w, h, false);
}

pub fn cursor_over(hwnd: HWND) -> bool {
    HOVERED.with_borrow(|hovered| hovered.contains(&hwnd))
}

/// Whether the pointer is over `hwnd`'s input region, as its last paint saw it.
pub fn note_hover(hwnd: HWND, hovered: bool) {
    let left = HOVERED.with_borrow_mut(|set| {
        if hovered {
            set.insert(hwnd);
            false
        } else {
            set.remove(&hwnd)
        }
    });
    if left && is_island(hwnd) {
        super::escape::let_go();
    }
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

/// Where a window is, in physical pixels. Not a menu's or an ordinary window's on Wayland, which
/// only the compositor knows.
pub fn window_rect(hwnd: HWND) -> Option<Rect> {
    if x11::on() {
        return x11::rect(xid(hwnd));
    }
    let bounds = layer_move::bounds(hwnd.0)?;
    let origin = bounds.origin + work_origin();
    let (left, top) = (physical(origin.x), physical(origin.y));
    let (width, height) = SIZES
        .with_borrow(|sizes| sizes.get(&hwnd).copied())
        .unwrap_or((physical(bounds.size.width), physical(bounds.size.height)));
    Some(Rect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    })
}

/// Only X11 lets a window step aside and come back.
pub fn set_visible(hwnd: HWND, visible: bool) {
    if x11::on() {
        x11::set_visible(xid(hwnd), visible);
    }
}

/// The window with the keyboard. Wayland tells only when it is one of breve's own.
pub fn foreground_window() -> HWND {
    if !x11::on() {
        return HWND(layer_keyboard::focused().unwrap_or_default());
    }
    HWND(x11::focused() as usize as *mut c_void)
}

/// Give the keyboard back to the window that had it before a palette took it. On Wayland the
/// compositor picks that window, once breve's lets go.
pub fn restore_foreground(previous: HWND) {
    if x11::on() {
        if !previous.0.is_null() {
            x11::give_back(xid(previous));
        }
        return;
    }
    let typing = TYPING.take();
    if !typing.0.is_null() {
        layer_keyboard::set(typing.0, KeyboardInteractivity::None);
    }
}

/// Give one of breve's layer surfaces the keyboard, until [`restore_foreground`] or its end. Most
/// compositors focus one that takes it on demand as it appears, and a click elsewhere takes it
/// away again; one that hasn't by the time it is on screen (Sway) is asked for it outright.
pub(super) fn take_keyboard(hwnd: HWND) {
    // The switcher hears its keys another way.
    if super::hold::held_by_switcher() {
        return;
    }
    super::escape::step_aside();
    TYPING.set(hwnd);
    later(hwnd, move |window, _| {
        layer_keyboard::set(hwnd.0, KeyboardInteractivity::OnDemand);
        // The first of these frames may be the one that puts the window on screen.
        window.on_next_frame(move |window, _| {
            window.on_next_frame(move |window, _| {
                if TYPING.get() == hwnd && !window.is_window_active() {
                    layer_keyboard::set(hwnd.0, KeyboardInteractivity::Exclusive);
                }
            });
        });
    });
}
