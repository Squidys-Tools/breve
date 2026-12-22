//! A window that covers a whole display, for what takes the screen over for a while: Spotless's
//! black-out, Magnify's frozen picture. On Windows a topmost popup placed over the monitor; on
//! Wayland a layer surface over every other, panels too, which can take the keyboard from all apps.

use gpui::{
    App, Bounds, Context, DisplayId, Render, Task, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowOptions, point, prelude::*, px,
    size,
};

use crate::os;
use model::float::Rect;

/// One display: how the OS names it for GPUI, its area in physical pixels, and its scale.
pub(crate) type Display = (Option<DisplayId>, Rect, f32);

/// Every display there is.
pub(crate) fn displays(cx: &App) -> Vec<Display> {
    os::displays::all(cx)
}

/// Open a window over `display`. With `keyboard` it takes the keys: on Wayland from every other app
/// for as long as it is open, on Windows by being the window in front. `build` makes its view.
pub(crate) fn open<V: 'static + Render>(
    cx: &mut App,
    display: Display,
    keyboard: bool,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) -> Task<gpui::Result<WindowHandle<V>>> {
    let (id, area, scale) = display;
    // To a 64th: a compositor cuts a size a hair under a whole pixel down to the one before.
    let logical = |v: i32| px((v as f32 / scale * 64.0).round() / 64.0);
    let bounds = Bounds::new(
        point(logical(area.left), logical(area.top)),
        size(
            logical(area.right - area.left),
            logical(area.bottom - area.top),
        ),
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Breve veil".into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        focus: keyboard,
        show: true,
        kind: os::veil_kind(keyboard),
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(1.0), px(1.0))),
        display_id: id,
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        if let Some(hwnd) = os::hwnd_of(window) {
            os::place_veil(hwnd, area, keyboard);
        }
        cx.new(|cx| build(window, cx))
    })
}
