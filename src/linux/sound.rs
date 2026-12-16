//! The desktop's own sounds: the freedesktop theme's file, played by whichever player the sound
//! server ships (`pw-play` with PipeWire, `paplay` with PulseAudio), on a thread that waits for it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::log::{LogErr, log};

/// The theme's "complete" sound, played without waiting for it.
pub fn chime() {
    let Some(file) = theme_sound("complete") else {
        log("no freedesktop sound theme for the chime");
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("breve-chime".into())
        .spawn(move || play(&file));
    spawned.log_err();
}

fn play(file: &Path) {
    for player in ["pw-play", "paplay"] {
        let child = Command::new(player)
            .arg(file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = child {
            child.wait().log_err();
            return;
        }
    }
    log("no pw-play or paplay for the chime");
}

fn theme_sound(name: &str) -> Option<PathBuf> {
    super::apps::data_dirs()
        .into_iter()
        .map(|dir| dir.join(format!("sounds/freedesktop/stereo/{name}.oga")))
        .find(|file| file.is_file())
}
