//! Which keys paste in a window, by its window class. Most apps, terminals included, paste on
//! Ctrl+V; PuTTY and KiTTY send it to the server as a control character, and paste on Shift+Insert.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteKeys {
    CtrlV,
    ShiftInsert,
}

/// The chord that pastes in a window of class `class`.
pub fn paste_keys(class: &str) -> PasteKeys {
    match class {
        "PuTTY" | "KiTTY" => PasteKeys::ShiftInsert,
        _ => PasteKeys::CtrlV,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminals_that_ignore_ctrl_v_get_shift_insert() {
        for class in ["PuTTY", "KiTTY"] {
            assert_eq!(paste_keys(class), PasteKeys::ShiftInsert, "{class}");
        }
    }

    #[test]
    fn everything_else_gets_ctrl_v() {
        for class in [
            "CASCADIA_HOSTING_WINDOW_CLASS",
            "mintty",
            "ConsoleWindowClass",
            "Notepad",
            "Chrome_WidgetWin_1",
            "",
        ] {
            assert_eq!(paste_keys(class), PasteKeys::CtrlV, "{class}");
        }
    }
}
