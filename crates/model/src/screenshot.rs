//! Screenshots parked on the shelf: telling a capture from any other copied image, naming its
//! file, and choosing which old ones to delete.

use std::path::PathBuf;
use std::time::Duration;

/// The exes Windows' capture tools copy from: Snipping Tool (Win+Shift+S and Print Screen),
/// and Snip & Sketch and the screen-clipping host of older builds.
const TOOLS: [&str; 3] = [
    "snippingtool.exe",
    "screenclippinghost.exe",
    "screensketch.exe",
];

/// How long a saved screenshot is kept once it is on neither the shelf nor the basket.
pub const KEEP: Duration = Duration::from_secs(7 * 86_400);

/// Whether an image copied by `exe` (its file name) is a screen capture.
pub fn is_capture_tool(exe: &str) -> bool {
    TOOLS.iter().any(|tool| exe.eq_ignore_ascii_case(tool))
}

/// A local date and time of day.
#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Named as Snipping Tool names its own (`Screenshot 2026-11-29 143012.png`), with ` (2)` and
/// up when `taken` says the name is in use.
pub fn file_name(stamp: Stamp, taken: impl Fn(&str) -> bool) -> String {
    let Stamp {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = stamp;
    let base = format!("Screenshot {year:04}-{month:02}-{day:02} {hour:02}{minute:02}{second:02}");
    let first = format!("{base}.png");
    if !taken(&first) {
        return first;
    }
    (2..)
        .map(|n| format!("{base} ({n}).png"))
        .find(|name| !taken(name))
        .unwrap_or(first)
}

/// The saved screenshots to delete: older than [`KEEP`] and on neither the shelf nor the
/// basket. `files` are each file with its age.
pub fn stale(files: Vec<(PathBuf, Duration)>, kept: &[PathBuf]) -> Vec<PathBuf> {
    files
        .into_iter()
        .filter(|(path, age)| *age > KEEP && !kept.contains(path))
        .map(|(path, _)| path)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAMP: Stamp = Stamp {
        year: 2026,
        month: 11,
        day: 9,
        hour: 4,
        minute: 5,
        second: 6,
    };

    #[test]
    fn only_capture_tools_make_screenshots() {
        assert!(is_capture_tool("SnippingTool.exe"));
        assert!(is_capture_tool("ScreenClippingHost.exe"));
        assert!(!is_capture_tool("mspaint.exe"));
        assert!(!is_capture_tool("SnippingTool.exe.bak"));
    }

    #[test]
    fn names_follow_snipping_tool_and_never_clash() {
        assert_eq!(
            file_name(STAMP, |_| false),
            "Screenshot 2026-11-09 040506.png"
        );
        let taken = [
            "Screenshot 2026-11-09 040506.png",
            "Screenshot 2026-11-09 040506 (2).png",
        ];
        assert_eq!(
            file_name(STAMP, |name| taken.contains(&name)),
            "Screenshot 2026-11-09 040506 (3).png"
        );
    }

    #[test]
    fn old_screenshots_go_unless_still_parked() {
        let day = Duration::from_secs(86_400);
        let (old, parked, fresh) = (
            PathBuf::from(r"C:\s\old.png"),
            PathBuf::from(r"C:\s\parked.png"),
            PathBuf::from(r"C:\s\fresh.png"),
        );
        let files = vec![
            (old.clone(), day * 8),
            (parked.clone(), day * 30),
            (fresh, day),
        ];
        assert_eq!(stale(files, &[parked]), vec![old]);
    }
}
