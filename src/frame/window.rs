//! A glass window of its own: a bare topmost popup with the notch's glass behind it, floating
//! as the tray icon's menu does, or hanging from the top edge as the clipboard palette does;
//! and the windows made at launch (the island's, the stash's, the floating player's).

use crate::os::HWND;
use gpui::{
    App, Bounds, Context, Entity, Pixels, Task, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowOptions, point, prelude::*, px,
    size,
};

use super::{ACRYLIC_TINT, Frame, Glass};
use crate::glass::place;
use crate::os::DropEvent;
use crate::{config, log, look, os};
use gpui_glass::DesktopGlass;
use model::float::Rect;

/// How an [`open_window`] sits and is glazed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// Centred where it opens, evenly glazed, with a menu's corners and the panel's lens where the
    /// glass has one.
    Floating,
    /// Hanging from the top edge of the monitor it opens on, a notch of its own, with the open
    /// notch's lens where the glass has one.
    Hanging,
    /// A round disc centred where it opens: Quick convert's ring.
    Disc,
    /// Centred where it opens, evenly glazed with the stash's corners, and with the open notch's
    /// lens where the glass has one: the window switcher.
    Panel,
}

/// What [`open_window`] makes.
pub(crate) struct Popup {
    /// Names it for the live checks; a bare popup shows none.
    pub title: &'static str,
    /// Physical screen pixels, on a monitor of `scale`.
    pub origin: (i32, i32),
    /// Logical pixels.
    pub size: (f32, f32),
    pub scale: f32,
    /// Takes the focus, or never does.
    pub activate: bool,
    pub shape: Shape,
}

/// GPUI opens a window on a later turn of its loop: `then` gets the outcome there.
pub(crate) fn when_open<V: 'static>(
    cx: &mut App,
    opening: Task<gpui::Result<WindowHandle<V>>>,
    then: impl FnOnce(gpui::Result<WindowHandle<V>>, &mut App) + 'static,
) {
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| then(opened, cx));
    })
    .detach();
}

/// A transparent, topmost glass window, as `popup` says. `build` makes its view.
pub(crate) fn open_window<V: 'static + Render>(
    cx: &mut App,
    popup: Popup,
    build: impl FnOnce(Option<HWND>, Frame, &mut Window, &mut Context<V>) -> V + 'static,
) -> Task<gpui::Result<WindowHandle<V>>> {
    let Popup {
        title,
        origin,
        size: size_px,
        scale,
        activate,
        shape,
    } = popup;
    let forced = config::get().glass;
    let mut glass = forced.unwrap_or(Glass::Blur);
    let black = forced.is_none() && look::is_black();
    let logical = |v: i32| px(v as f32 / scale);
    let at = point(logical(origin.0), logical(origin.1));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            at,
            size(px(size_px.0), px(size_px.1)),
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        focus: activate,
        show: true,
        kind: match shape {
            Shape::Panel => os::panel_kind(at),
            Shape::Hanging => os::window_kind(true, at, activate),
            Shape::Disc => os::free_kind(at),
            Shape::Floating => os::window_kind(false, at, activate),
        },
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(1.0), px(1.0))),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        let hwnd = os::hwnd_of(window);
        let mut backdrop = None;
        if let Some(hwnd) = hwnd {
            if activate {
                os::apply_focus_styles(hwnd);
            } else {
                os::apply_overlay_styles(hwnd);
            }
            if let Some(kind) = glass.backdrop() {
                let to_px = |v: f32| (v * scale).round() as i32;
                let left = match shape {
                    // Its origin is the point it hangs from the middle of.
                    Shape::Hanging => origin.0 - to_px(size_px.0) / 2,
                    Shape::Floating | Shape::Disc | Shape::Panel => origin.0,
                };
                let still = Rect {
                    left,
                    top: origin.1,
                    right: left + to_px(size_px.0),
                    bottom: origin.1 + to_px(size_px.1),
                };
                match DesktopGlass::new(window, kind, place(Some(still), scale), cx) {
                    Ok(made) => backdrop = Some(made),
                    Err(err) => {
                        log(&format!("{title} glass unavailable ({err}); acrylic"));
                        glass = Glass::Acrylic;
                    }
                }
            }
            if glass == Glass::Acrylic {
                os::round_corners(hwnd);
                if !black {
                    os::set_acrylic(hwnd, Some(ACRYLIC_TINT));
                }
            }
        }
        let frame = Frame::new(hwnd, scale, glass, black, backdrop);
        let to_px = |v: f32| (v * scale).round() as i32;
        let center = (
            origin.0 + to_px(size_px.0) / 2,
            origin.1 + to_px(size_px.1) / 2,
        );
        let frame = match shape {
            Shape::Floating => frame.menu(),
            Shape::Hanging => frame.hanging(),
            Shape::Disc => frame.disc(),
            Shape::Panel => frame.panel(),
        };
        let mut frame = match (look::lens(), shape) {
            (Some(live), Shape::Hanging) => frame.with_hanging_lens(size_px, live, cx),
            (Some(live), Shape::Floating | Shape::Disc | Shape::Panel) => {
                frame.with_panel_lens(size_px, live, cx)
            }
            (None, _) => frame,
        };
        if shape != Shape::Hanging {
            frame.float_at(center, scale);
        }
        cx.new(|cx| build(hwnd, frame, window, cx))
    })
}

/// Open one of breve's glass windows: transparent, never activated, click-through until it is
/// given a shape, with the compositor's blur behind it (or acrylic where that can't start), and
/// a drop target that reports refused drags on `refusals`, if given. `build` makes its view.
#[expect(
    clippy::too_many_arguments,
    reason = "each is a different window's choice"
)]
pub(crate) fn open_glass<V: 'static + Render>(
    cx: &mut App,
    bounds: Bounds<Pixels>,
    mut glass: Glass,
    black: bool,
    hanging: bool,
    refusals: Option<async_channel::Sender<DropEvent>>,
    previous_foreground: HWND,
    build: impl FnOnce(Option<HWND>, Glass, Option<DesktopGlass>, &mut Window, &mut App) -> Entity<V>
    + 'static,
) -> Task<gpui::Result<WindowHandle<V>>> {
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // `appears_transparent: false` stops GPUI insetting the client area by an
            // invisible resize frame; `apply_overlay_styles` then removes the caption
            // that Windows would otherwise add.
            titlebar: Some(TitlebarOptions {
                title: None,
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_min_size: Some(size(px(1.0), px(1.0))),
            focus: false,
            show: true,
            kind: os::window_kind(hanging, bounds.origin, false),
            // Only lets a `WindowControlArea::Drag` element be a caption (the stash's handle);
            // every other hit test is still Windows' own.
            is_movable: true,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        },
        move |window, cx| {
            let hwnd = os::hwnd_of(window);
            let mut backdrop = None;
            if let Some(hwnd) = hwnd {
                os::apply_overlay_styles(hwnd);
                if let Some(kind) = glass.backdrop() {
                    match DesktopGlass::new(window, kind, place(None, window.scale_factor()), cx) {
                        Ok(b) => backdrop = Some(b),
                        Err(e) => {
                            log(&format!("compositor glass unavailable ({e}); acrylic"));
                            glass = Glass::Acrylic;
                        }
                    }
                }
                if glass == Glass::Acrylic {
                    os::round_corners(hwnd);
                    // After GPUI has applied its own background appearance, so ours wins.
                    if !black {
                        os::set_acrylic(hwnd, Some(ACRYLIC_TINT));
                    }
                }
                if let Some(refusals) = refusals {
                    os::watch_drop_refusals(hwnd, refusals);
                }
                os::restore_foreground(previous_foreground);
            }
            build(hwnd, glass, backdrop, window, cx)
        },
    )
}
