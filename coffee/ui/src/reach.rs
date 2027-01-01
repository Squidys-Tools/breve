//! Which of the screen is breve's just now. Its window is larger than what shows in it, and a press anywhere else in it
//! has to go to what is underneath.

use breve_core::{App, clipboard, launcher, layout};
use coffee::Rect;

use crate::hung::Hung;
use crate::notch;

/// What takes presses, `middle` being where breve hangs from the window's top edge.
pub fn reach(app: &App, middle: f32) -> Vec<Rect> {
    let look = app.notch.look();
    let mut held = match notch::hung(look) {
        Some(hung) => hung.held(middle),
        None => vec![Rect {
            x: middle - notch::EDGE.0 / 2.0,
            y: 0.0,
            w: notch::EDGE.0,
            h: notch::EDGE.1,
        }],
    };
    if look.strip >= 0.5 {
        held.push(Rect {
            x: middle - layout::SWITCH.0 / 2.0,
            y: look.height - look.lift,
            w: layout::SWITCH.0,
            h: look.strip,
        });
    }
    let sheets = [
        (&app.launcher.sheet, launcher::SIZE),
        (&app.clipboard.sheet, clipboard::SIZE),
    ];
    for (sheet, size) in sheets {
        if sheet.is_seen() {
            held.extend(Hung::sheet(0.0, size, sheet.spread()).held(middle));
        }
    }
    held
}
