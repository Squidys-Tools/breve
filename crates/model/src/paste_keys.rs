//! Which keys paste in a window, by its window class. Most apps, Windows Terminal and the
//! console host paste on Ctrl+V; mintty (Git Bash, MSYS2, Cygwin) and PuTTY pass Ctrl+V to the
//! shell as a control character, and paste on Shift+Insert.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteKeys {
    CtrlV,
    ShiftInsert,
}

/// The chord that pastes in a window of class `class`.
pub fn paste_keys(class: &str) -> PasteKeys {
    match class {
        "mintty" | "PuTTY" | "KiTTY" => PasteKeys::ShiftInsert,
        _ => PasteKeys::CtrlV,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminals_that_ignore_ctrl_v_get_shift_insert() {
        for class in ["mintty", "PuTTY", "KiTTY"] {
            assert_eq!(paste_keys(class), PasteKeys::ShiftInsert, "{class}");
        }
    }

    #[test]
    fn everything_else_gets_ctrl_v() {
        for class in [
            "CASCADIA_HOSTING_WINDOW_CLASS",
            "ConsoleWindowClass",
            "Notepad",
            "Chrome_WidgetWin_1",
            "",
        ] {
            assert_eq!(paste_keys(class), PasteKeys::CtrlV, "{class}");
        }
    }
}
