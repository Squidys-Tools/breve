//! The active window as EWMH tells it, and asking the window manager to move it. An app that draws
//! its own shadow counts it in its window (`_GTK_FRAME_EXTENTS`); one the window manager frames
//! has a title bar and borders outside it (`_NET_FRAME_EXTENTS`). What is read and asked for here is
//! what is seen: the frame, without a shadow.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::App;
use image::RgbaImage;
use image::imageops::{self, FilterType};
use x11rb::connection::Connection;
use x11rb::properties::{WmClass, WmSizeHints};
use x11rb::protocol::randr::{ConnectionExt as _, MonitorInfo};
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask};
use x11rb::rust_connection::RustConnection;

use crate::log::LogErr;
use crate::os::{self, toplevels, x11};
use crate::veil::Display;
use model::arrange::{Placement, Window};
use model::float::Rect;

type Failed = Box<dyn std::error::Error + Send + Sync>;

/// `_NET_WM_STATE`'s actions.
const REMOVE: u32 = 0;
const ADD: u32 = 1;
/// A request from a pager, which a window manager grants where it might refuse an app's own.
const PAGER: u32 = 2;
/// How long a window manager is given to restore a window, and how often it is looked at.
const RESTORES_IN: Duration = Duration::from_millis(300);
const LOOK_EVERY: Duration = Duration::from_millis(10);
/// `_NET_MOVERESIZE_WINDOW`: x, y, width and height are all given, from the frame's top left.
const MOVE_RESIZE: u32 = 1 | 0b1111 << 8 | PAGER << 12;

/// The window to arrange, and its app's icon file.
pub struct Front {
    pub window: Window,
    pub exe: Option<PathBuf>,
}

/// The active window, if it can be arranged: an ordinary one, not fullscreen.
pub fn front() -> Option<Front> {
    Desktop::new()?.front().log_err()?
}

/// `front`'s icon, `size` pixels square: the window's own, else its app's.
pub fn icon(front: &Front, size: i32) -> Option<RgbaImage> {
    let own = Desktop::new().and_then(|desktop| {
        let side = u32::try_from(size).ok()?;
        desktop
            .icon(front.window.id as u32, side)
            .log_err()
            .flatten()
    });
    own.or_else(|| os::thumbnail::file(front.exe.as_deref()?, size))
}

/// Every monitor. GPUI knows an X screen only as a whole, however many monitors it spans.
pub fn displays(cx: &App) -> Vec<Display> {
    let whole = os::displays::all(cx);
    let monitors = Desktop::new().and_then(|desktop| desktop.monitors().log_err());
    match (whole.first(), monitors) {
        (Some(&(id, _, scale)), Some(monitors)) if !monitors.is_empty() => {
            monitors.into_iter().map(|area| (id, area, scale)).collect()
        }
        _ => whole,
    }
}

/// Whether a see-through window is: without a compositor it is drawn black.
pub fn sees_through() -> bool {
    Desktop::new().is_some_and(|desktop| desktop.composited().log_err().unwrap_or_default())
}

/// The part of `area` the desktop's panels leave free.
pub fn work_area(area: Rect) -> Rect {
    (Desktop::new().and_then(|desktop| desktop.work_area().log_err().flatten()))
        .and_then(|work| overlap(work, area))
        .unwrap_or(area)
}

/// Put window `id` at `to`, on a thread of its own: a maximized window takes a moment to let go.
pub fn place(id: usize, to: Placement) {
    (std::thread::Builder::new().name("breve-arrange-place".into()))
        .spawn(move || {
            if let Some(desktop) = Desktop::new() {
                desktop.place(id as u32, to).log_err();
            }
        })
        .log_err();
}

fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let both = Rect {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    };
    (both.left < both.right && both.top < both.bottom).then_some(both)
}

/// What lies outside a window's own rectangle: left, right, top, bottom, as the extents list them.
type Extents = [i32; 4];

struct Desktop {
    connection: &'static RustConnection,
    root: u32,
}

impl Desktop {
    fn new() -> Option<Self> {
        let connection = x11::connection()?;
        let root = connection.setup().roots.first()?.root;
        Some(Self { connection, root })
    }

    fn atom(&self, name: &str) -> Result<u32, Failed> {
        Ok((self.connection.intern_atom(false, name.as_bytes())?)
            .reply()?
            .atom)
    }

    fn property(&self, window: u32, name: &str) -> Result<Vec<u32>, Failed> {
        let reply = (self.connection)
            .get_property(false, window, self.atom(name)?, AtomEnum::ANY, 0, 1024)?
            .reply()?;
        Ok(reply.value32().map(Iterator::collect).unwrap_or_default())
    }

    fn composited(&self) -> Result<bool, Failed> {
        let manager = self.atom("_NET_WM_CM_S0")?;
        let owner = self.connection.get_selection_owner(manager)?.reply()?.owner;
        Ok(owner != x11rb::NONE)
    }

    fn monitors(&self) -> Result<Vec<Rect>, Failed> {
        let reply = (self.connection.randr_get_monitors(self.root, true)?).reply()?;
        let area = |monitor: &MonitorInfo| {
            let (left, top) = (i32::from(monitor.x), i32::from(monitor.y));
            Rect {
                left,
                top,
                right: left + i32::from(monitor.width),
                bottom: top + i32::from(monitor.height),
            }
        };
        Ok(reply.monitors.iter().map(area).collect())
    }

    /// The window's icon nearest above `side`, else its largest, as BGRA.
    fn icon(&self, id: u32, side: u32) -> Result<Option<RgbaImage>, Failed> {
        // In 32-bit units: a few pictures of up to 512 pixels square.
        const MOST: u32 = 1 << 20;
        let name = self.atom("_NET_WM_ICON")?;
        let reply = (self.connection)
            .get_property(false, id, name, AtomEnum::CARDINAL, 0, MOST)?
            .reply()?;
        let data: Vec<u32> = reply.value32().map(Iterator::collect).unwrap_or_default();
        let mut rest = data.as_slice();
        let mut best: Option<(u32, u32, &[u32])> = None;
        while let [width, height, after @ ..] = rest {
            let Some((pixels, next)) = usize::try_from(u64::from(*width) * u64::from(*height))
                .ok()
                .filter(|count| *count > 0)
                .and_then(|count| after.split_at_checked(count))
            else {
                break;
            };
            let better = best.is_none_or(|(had, _, _)| match had >= side {
                true => (side..had).contains(width),
                false => *width > had,
            });
            if better {
                best = Some((*width, *height, pixels));
            }
            rest = next;
        }
        Ok(best.and_then(|(width, height, pixels)| {
            let bytes = pixels.iter().flat_map(|argb| argb.to_le_bytes()).collect();
            let whole = RgbaImage::from_raw(width, height, bytes)?;
            Some(imageops::resize(&whole, side, side, FilterType::Lanczos3))
        }))
    }

    fn front(&self) -> Result<Option<Front>, Failed> {
        let active = self.property(self.root, "_NET_ACTIVE_WINDOW")?;
        let Some(&id) = active.first().filter(|&&id| id != 0) else {
            return Ok(None);
        };
        let kinds = self.property(id, "_NET_WM_WINDOW_TYPE")?;
        for kind in ["_NET_WM_WINDOW_TYPE_DESKTOP", "_NET_WM_WINDOW_TYPE_DOCK"] {
            if kinds.contains(&self.atom(kind)?) {
                return Ok(None);
            }
        }
        let states = self.property(id, "_NET_WM_STATE")?;
        if states.contains(&self.atom("_NET_WM_STATE_FULLSCREEN")?) {
            return Ok(None);
        }
        let maximized = states.contains(&self.atom("_NET_WM_STATE_MAXIMIZED_VERT")?)
            && states.contains(&self.atom("_NET_WM_STATE_MAXIMIZED_HORZ")?);
        let frame = self.frame(id)?;
        let hints = WmSizeHints::get_normal_hints(self.connection, id)?.reply()?;
        let fixed =
            hints.is_some_and(|hints| hints.min_size.is_some() && hints.min_size == hints.max_size);
        let class = WmClass::get(self.connection, id)?.reply()?;
        let exe = class.and_then(|class| {
            [class.class(), class.instance()]
                .iter()
                .find_map(|name| toplevels::icon(&String::from_utf8_lossy(name)))
        });
        Ok(Some(Front {
            window: Window {
                id: id as usize,
                frame,
                restored: if maximized { middle(frame) } else { frame },
                maximized,
                resizable: !fixed,
            },
            exe,
        }))
    }

    /// What is seen of the window.
    fn frame(&self, id: u32) -> Result<Rect, Failed> {
        let geometry = self.connection.get_geometry(id)?.reply()?;
        let corner = (self.connection.translate_coordinates(id, self.root, 0, 0)?).reply()?;
        let [left, right, top, bottom] = self.extents(id)?;
        let (x, y) = (i32::from(corner.dst_x), i32::from(corner.dst_y));
        Ok(Rect {
            left: x - left,
            top: y - top,
            right: x + i32::from(geometry.width) + right,
            bottom: y + i32::from(geometry.height) + bottom,
        })
    }

    /// The window manager's frame round the window, or less than nothing for the window's own
    /// shadow.
    fn extents(&self, id: u32) -> Result<Extents, Failed> {
        let read = |name: &str| -> Result<Option<Extents>, Failed> {
            let sides: Vec<i32> = (self.property(id, name)?.into_iter())
                .map(|side| i32::try_from(side).unwrap_or_default())
                .collect();
            Ok(sides.try_into().ok())
        };
        if let Some(shadow) = read("_GTK_FRAME_EXTENTS")? {
            return Ok(shadow.map(|side| -side));
        }
        Ok(read("_NET_FRAME_EXTENTS")?.unwrap_or_default())
    }

    fn work_area(&self) -> Result<Option<Rect>, Failed> {
        let current = self.property(self.root, "_NET_CURRENT_DESKTOP")?;
        let at = current.first().map_or(0, |&at| at as usize) * 4;
        let areas = self.property(self.root, "_NET_WORKAREA")?;
        let Some(&[x, y, width, height]) = areas.get(at..at + 4) else {
            return Ok(None);
        };
        let side = |value: u32| i32::try_from(value).unwrap_or_default();
        Ok(Some(Rect {
            left: side(x),
            top: side(y),
            right: side(x) + side(width),
            bottom: side(y) + side(height),
        }))
    }

    fn place(&self, id: u32, to: Placement) -> Result<(), Failed> {
        match to {
            Placement::Maximized(work) => {
                // A window maximizes on the display it is on.
                if overlap(self.frame(id)?, work).is_none() {
                    self.maximize(id, REMOVE)?;
                    self.move_to(id, middle(work))?;
                }
                self.maximize(id, ADD)?;
            }
            Placement::Frame(wanted) => {
                if self.maximized(id)? {
                    self.restore(id)?;
                }
                self.move_to(id, wanted)?;
            }
        }
        Ok(self.connection.flush()?)
    }

    /// Whether the window is maximized either way.
    fn maximized(&self, id: u32) -> Result<bool, Failed> {
        let states = self.property(id, "_NET_WM_STATE")?;
        Ok(states.contains(&self.atom("_NET_WM_STATE_MAXIMIZED_VERT")?)
            || states.contains(&self.atom("_NET_WM_STATE_MAXIMIZED_HORZ")?))
    }

    /// Restore the window, and wait for the frame it gets back: some window managers take a
    /// maximized one's borders off, and the size asked for next is reckoned with them.
    fn restore(&self, id: u32) -> Result<(), Failed> {
        let maximized = self.extents(id)?;
        self.maximize(id, REMOVE)?;
        self.connection.flush()?;
        let asked = Instant::now();
        let mut restored = None;
        while asked.elapsed() < RESTORES_IN {
            std::thread::sleep(LOOK_EVERY);
            if restored.is_none() && !self.maximized(id)? {
                restored = Some(Instant::now());
            }
            // The state may be told before the borders are.
            let settled = restored.is_some_and(|at| at.elapsed() >= 5 * LOOK_EVERY);
            if settled || (restored.is_some() && self.extents(id)? != maximized) {
                break;
            }
        }
        Ok(())
    }

    fn maximize(&self, id: u32, action: u32) -> Result<(), Failed> {
        let vertical = self.atom("_NET_WM_STATE_MAXIMIZED_VERT")?;
        let horizontal = self.atom("_NET_WM_STATE_MAXIMIZED_HORZ")?;
        self.ask(
            id,
            "_NET_WM_STATE",
            [action, vertical, horizontal, PAGER, 0],
        )
    }

    fn move_to(&self, id: u32, wanted: Rect) -> Result<(), Failed> {
        let [left, right, top, bottom] = self.extents(id)?;
        // The place is the frame's corner, or a shadow's; the size is the window's own.
        let (shadow_left, shadow_top) = (left.min(0), top.min(0));
        let width = wanted.right - wanted.left - left - right;
        let height = wanted.bottom - wanted.top - top - bottom;
        self.ask(
            id,
            "_NET_MOVERESIZE_WINDOW",
            [
                MOVE_RESIZE,
                (wanted.left + shadow_left) as u32,
                (wanted.top + shadow_top) as u32,
                width.max(1) as u32,
                height.max(1) as u32,
            ],
        )
    }

    fn ask(&self, id: u32, message: &str, data: [u32; 5]) -> Result<(), Failed> {
        let event = ClientMessageEvent::new(32, id, self.atom(message)?, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.connection.send_event(false, self.root, mask, event)?;
        Ok(())
    }
}

/// The middle of `area`: X11 doesn't tell where a maximized window goes when it is restored.
fn middle(area: Rect) -> Rect {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    Rect {
        left: area.left + width / 6,
        top: area.top + height / 6,
        right: area.right - width / 6,
        bottom: area.bottom - height / 6,
    }
}
