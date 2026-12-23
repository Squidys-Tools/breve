//! The command line breve stores to start itself (the Run key's value, a desktop
//! entry's `Exec`), and an argument of one it hands to another app on Windows.

use std::path::{Path, PathBuf};

/// The exe, quoted so a path with spaces works.
pub fn command_for(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// The exe path inside a command line (quoted, or the whole string if it isn't).
pub fn exe_in(command: &str) -> PathBuf {
    let command = command.trim();
    match command.strip_prefix('"') {
        Some(rest) => PathBuf::from(rest.split('"').next().unwrap_or(rest)),
        None => PathBuf::from(command),
    }
}

/// `word`, which has no quotes in it, as one argument of a Windows command line. A backslash
/// before the closing quote would escape it, so those at the end are doubled.
pub fn argument(word: &str) -> String {
    let bare = word.trim_end_matches('\\');
    let trailing = &word[bare.len()..];
    format!("\"{word}{trailing}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_argument_keeps_its_spaces_and_last_backslash() {
        assert_eq!(
            argument(r"--file=C:\My Files\a.txt"),
            r#""--file=C:\My Files\a.txt""#
        );
        assert_eq!(argument(r"--file=D:\"), r#""--file=D:\\""#);
    }

    #[test]
    fn command_is_quoted_and_parses_back() {
        for exe in [r"C:\Program Files\breve\breve.exe", "/opt/my apps/breve"] {
            let command = command_for(Path::new(exe));
            assert_eq!(command, format!("\"{exe}\""));
            assert_eq!(exe_in(&command), Path::new(exe));
        }
        // An unquoted value (written by hand) is taken whole.
        assert_eq!(exe_in(r"C:\breve.exe"), Path::new(r"C:\breve.exe"));
    }
}
