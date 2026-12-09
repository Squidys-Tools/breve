//! The launcher's window. (Stub: the view worker fills this in.)

use gpui::App;

/// Open the launcher on the monitor under the cursor, or fold it if it is open. `previous` is
/// the window that was in front, which gets the focus back on Esc.
pub(crate) fn toggle(_cx: &mut App, _previous: usize) {}

/// Open the launcher; one already open stays.
pub(crate) fn show(_cx: &mut App, _previous: usize) {}
