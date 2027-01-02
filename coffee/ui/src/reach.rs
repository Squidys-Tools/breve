//! Which of the screen is breve's just now. Its window is larger than what shows in it, and a press anywhere else in it
//! has to go to what is underneath.

use breve_core::float::Float;
use breve_core::{App, clipboard, floating, launcher, layout, stash};
use coffee::Rect;

use crate::cards::places;
use crate::hung::Hung;
use crate::notch;
use crate::slab::place;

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

/// The same of the stage in the screen's corner.
pub fn reach_in_corner(app: &App) -> Vec<Rect> {
    let transform = &app.transform;
    if let Some(cards) = &transform.cards {
        return places(cards);
    }
    (transform.look().into_iter())
        .map(|look| place(look.body))
        .collect()
}

/// The same of the stash's stage. With its menu open a press anywhere on it is breve's, and puts that away.
pub fn reach_in_stash(app: &App) -> Vec<Rect> {
    let whole = Rect {
        x: 0.0,
        y: 0.0,
        w: stash::STAGE.0,
        h: stash::STAGE.1,
    };
    match app.stash.menu {
        Some(_) => vec![whole],
        None => of_float(&app.stash.float, stash::STAGE),
    }
}

/// The same of the floating player's stage.
pub fn reach_in_player(app: &App) -> Vec<Rect> {
    of_float(&app.floating.float, floating::STAGE)
}

fn of_float(float: &Float, stage: (f32, f32)) -> Vec<Rect> {
    let look = float.look(stage).filter(|_| float.is_open());
    look.into_iter().map(|look| place(look.body)).collect()
}
