//! The command line breve stores to start itself: the Run key's value, a desktop entry's `Exec`.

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

#[cfg(test)]
mod tests {
    use super::*;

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
