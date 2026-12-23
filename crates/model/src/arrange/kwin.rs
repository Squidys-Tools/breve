//! What KWin's script tells of its windows and screens, and where it is to put one. KWin counts in
//! logical pixels, whatever each screen's scale; arranging counts in physical ones.

use serde::{Deserialize, Serialize};

use super::{Placement, Window, inner};
use crate::float::Rect;

/// A rectangle as KWin's scripts write one, logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
struct Point {
    x: f64,
    y: f64,
}

#[derive(Clone, Debug, Deserialize)]
struct Told {
    pointer: Point,
    window: ToldWindow,
    screens: Vec<ToldScreen>,
}

#[derive(Clone, Debug, Deserialize)]
struct ToldWindow {
    id: String,
    app: String,
    screen: String,
    frame: Area,
    maximized: bool,
    resizable: bool,
}

#[derive(Clone, Debug, Deserialize)]
struct ToldScreen {
    name: String,
    scale: f64,
    area: Area,
    work: Area,
}

/// The desktop as the key went down.
#[derive(Clone, Debug, PartialEq)]
pub struct Desk {
    pub window: Window,
    /// KWin's own id for the window, whole.
    pub uuid: String,
    /// The app's id, for its icon.
    pub app: String,
    pub pointer: (i32, i32),
    pub screens: Vec<DeskScreen>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeskScreen {
    /// As KWin names its output ("DP-1").
    pub name: String,
    pub area: Rect,
    pub work: Rect,
    pub scale: f32,
    /// Its top left in KWin's pixels.
    corner: (f64, f64),
}

/// What the script is to do with the window.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Order {
    /// How its id begins, in KWin's spelling.
    pub id: String,
    pub screen: String,
    pub frame: Area,
    pub maximize: bool,
}

impl DeskScreen {
    fn new(told: ToldScreen, spread: f64) -> Self {
        let physical = |logical: f64| (logical * told.scale).round() as i32;
        let (left, top) = (
            (told.area.x * spread).round() as i32,
            (told.area.y * spread).round() as i32,
        );
        let area = Rect {
            left,
            top,
            right: left + physical(told.area.width),
            bottom: top + physical(told.area.height),
        };
        let mut screen = Self {
            name: told.name,
            area,
            work: area,
            scale: told.scale as f32,
            corner: (told.area.x, told.area.y),
        };
        screen.work = screen.physical(told.work);
        screen
    }

    fn at(&self, x: f64, y: f64) -> (i32, i32) {
        let scale = f64::from(self.scale);
        (
            self.area.left + ((x - self.corner.0) * scale).round() as i32,
            self.area.top + ((y - self.corner.1) * scale).round() as i32,
        )
    }

    fn physical(&self, area: Area) -> Rect {
        let (left, top) = self.at(area.x, area.y);
        let (right, bottom) = self.at(area.x + area.width, area.y + area.height);
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    fn logical(&self, rect: Rect) -> Area {
        let scale = f64::from(self.scale);
        Area {
            x: self.corner.0 + f64::from(rect.left - self.area.left) / scale,
            y: self.corner.1 + f64::from(rect.top - self.area.top) / scale,
            width: f64::from(rect.right - rect.left) / scale,
            height: f64::from(rect.bottom - rect.top) / scale,
        }
    }

    fn holds(&self, (x, y): (i32, i32)) -> bool {
        let area = self.area;
        (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
    }
}

impl Desk {
    /// Read what the script told. None if it makes no sense.
    pub fn read(told: &str) -> Option<Self> {
        let told: Told = serde_json::from_str(told).ok()?;
        // Screens stand apart by the largest scale, so those of different ones never overlap.
        let scales = told.screens.iter().map(|screen| screen.scale);
        let spread = scales.clone().reduce(f64::max)?;
        if scales.reduce(f64::min)? <= 0.0 {
            return None;
        }
        let on_screen = |area: Area, point: Point| {
            (area.x..area.x + area.width).contains(&point.x)
                && (area.y..area.y + area.height).contains(&point.y)
        };
        let pointed = (told.screens.iter())
            .position(|screen| on_screen(screen.area, told.pointer))
            .unwrap_or_default();
        let screens: Vec<DeskScreen> = (told.screens.into_iter())
            .map(|screen| DeskScreen::new(screen, spread))
            .collect();
        let own = (screens.iter())
            .find(|screen| screen.name == told.window.screen)
            .or(screens.first())?;
        let frame = own.physical(told.window.frame);
        let window = Window {
            id: number(&told.window.id)?,
            frame,
            restored: if told.window.maximized {
                inner(frame)
            } else {
                frame
            },
            maximized: told.window.maximized,
            resizable: told.window.resizable,
        };
        let pointer = screens.get(pointed)?.at(told.pointer.x, told.pointer.y);
        Some(Self {
            window,
            uuid: told.window.id,
            app: told.window.app,
            pointer,
            screens,
        })
    }

    /// Put window `id` at `to`, in KWin's terms.
    pub fn order(&self, id: usize, to: Placement) -> Option<Order> {
        let (rect, maximize) = match to {
            // Restored, it is then in the middle of the screen it was sent to.
            Placement::Maximized(work) => (inner(work), true),
            Placement::Frame(rect) => (rect, false),
        };
        let centre = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        let screen = (self.screens.iter())
            .find(|screen| screen.holds(centre))
            .or(self.screens.first())?;
        Some(Order {
            id: spelled(id),
            screen: screen.name.clone(),
            frame: screen.logical(rect),
            maximize,
        })
    }
}

/// The first 64 bits of a UUID, enough to tell windows apart.
fn number(uuid: &str) -> Option<usize> {
    let digits: String = uuid.chars().filter(char::is_ascii_hexdigit).collect();
    let first = u64::from_str_radix(digits.get(..16)?, 16).ok()?;
    usize::try_from(first).ok()
}

/// How the UUID that begins with `number` is written, as far as is known.
fn spelled(number: usize) -> String {
    let digits = format!("{number:016x}");
    format!("{{{}-{}-{}-", &digits[..8], &digits[8..12], &digits[12..])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 150% screen of 1280x800 with a 40 pixel panel, and a 100% one of 1000x800 right of it.
    const TOLD: &str = r#"{
        "pointer": {"x": 1380, "y": 100},
        "window": {
            "id": "{6825420c-655f-403f-9f84-097656094bc8}", "app": "org.kde.kate", "screen": "DP-1",
            "frame": {"x": 100, "y": 50, "width": 640, "height": 480},
            "maximized": false, "resizable": true
        },
        "screens": [
            {"name": "DP-1", "scale": 1.5,
             "area": {"x": 0, "y": 0, "width": 1280, "height": 800},
             "work": {"x": 0, "y": 0, "width": 1280, "height": 760}},
            {"name": "DP-2", "scale": 1,
             "area": {"x": 1280, "y": 0, "width": 1000, "height": 800},
             "work": {"x": 1280, "y": 0, "width": 1000, "height": 800}}
        ]
    }"#;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn screens_of_two_scales_are_physical_and_stand_apart() {
        let desk = Desk::read(TOLD).unwrap();
        assert_eq!(desk.screens[0].area, rect(0, 0, 1920, 1200));
        assert_eq!(desk.screens[0].work, rect(0, 0, 1920, 1140));
        assert_eq!(desk.screens[1].area, rect(1920, 0, 2920, 800));
        assert_eq!(desk.window.frame, rect(150, 75, 1110, 795));
        assert_eq!(desk.pointer, (2020, 100));
    }

    #[test]
    fn a_place_goes_back_in_the_pixels_of_the_screen_it_is_on() {
        let desk = Desk::read(TOLD).unwrap();
        let id = desk.window.id;
        let order = desk.order(id, Placement::Frame(rect(960, 0, 1920, 1140)));
        let area = |x, y, width, height| Area {
            x,
            y,
            width,
            height,
        };
        let there = order.unwrap();
        assert!("{6825420c-655f-403f-9f84-097656094bc8}".starts_with(&there.id));
        assert_eq!(there.screen, "DP-1");
        assert_eq!(there.frame, area(640.0, 0.0, 640.0, 760.0));
        let other = desk.order(id, Placement::Maximized(desk.screens[1].work));
        let other = other.unwrap();
        assert!(other.maximize);
        assert_eq!(other.screen, "DP-2");
        assert!(other.frame.x > 1280.0);
    }

    #[test]
    fn nonsense_is_no_desk() {
        assert_eq!(Desk::read("{}"), None);
        assert_eq!(
            Desk::read(&TOLD.replace("6825420c-655f-403f-9f84-", "")),
            None
        );
        assert_eq!(
            Desk::read(
                &TOLD
                    .replace("1.5", "0")
                    .replace("\"scale\": 1", "\"scale\": 0")
            ),
            None
        );
    }
}
