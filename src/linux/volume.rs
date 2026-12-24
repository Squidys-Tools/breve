//! The output volume, for the HUD. The desktop keeps its volume keys, so breve watches the
//! default output instead and shows each change it makes: `pactl subscribe`, which PulseAudio
//! and PipeWire's pulse server both answer, says when a sink changes, and `pactl` is asked for
//! the default one's volume then. Nothing polls.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use super::outputs;
use crate::log::{LogErr, log};

/// The Volume HUD setting (`keys::take_volume`): off, changes are followed but not shown.
pub(super) static SHOWN: AtomicBool = AtomicBool::new(true);

/// Report the default output's level (0 to 1) and whether it is muted each time it changes.
pub fn start(report: impl Fn(f32, bool) + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("breve-volume".into())
        .spawn(move || {
            if let Err(why) = run(&report) {
                log(&format!("no volume HUD ({why})"));
            }
        });
    spawned.log_err();
}

fn run(report: &dyn Fn(f32, bool)) -> std::io::Result<()> {
    let mut child = pactl()
        .arg("subscribe")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let output = child.stdout.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
    // The first reading is where the volume starts, not a change to show.
    let mut last = read();
    for line in BufReader::new(output).lines() {
        let line = line?;
        if is_other_outputs(&line) {
            outputs::changed();
        }
        if !is_output_change(&line) {
            continue;
        }
        let now = read();
        if now != last
            && let Some((level, muted)) = now
            && SHOWN.load(Ordering::Relaxed)
        {
            report(level, muted);
        }
        last = now;
    }
    child.wait().log_err();
    Ok(())
}

/// `pactl` in English, whose words are read here, whatever the desktop's language.
fn pactl() -> Command {
    let mut pactl = Command::new("pactl");
    pactl.env("LC_ALL", "C");
    pactl
}

/// `Event 'change' on sink #56`, or the server's default output changing.
fn is_output_change(line: &str) -> bool {
    line.starts_with("Event 'change' on sink ") || line.starts_with("Event 'change' on server")
}

/// An output came or went, or another one plays.
fn is_other_outputs(line: &str) -> bool {
    line.starts_with("Event 'new' on sink ")
        || line.starts_with("Event 'remove' on sink ")
        || line.starts_with("Event 'change' on server")
}

/// The default output's level and mute.
pub(super) fn read() -> Option<(f32, bool)> {
    let ask = |what: &str| {
        let output = pactl()
            .args([what, "@DEFAULT_SINK@"])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let level = level(&ask("get-sink-volume")?)?;
    let muted = ask("get-sink-mute")?.trim().ends_with("yes");
    Some((level, muted))
}

/// The first channel's percent in `Volume: front-left: 32768 /  50% / -18.06 dB, ...`.
fn level(text: &str) -> Option<f32> {
    let percent = text.split('/').nth(1)?.trim().strip_suffix('%')?;
    Some(percent.trim().parse::<f32>().ok()? / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pactl_volume_and_events_are_read() {
        let volume = "Volume: front-left: 32768 /  50% / -18.06 dB,   front-right: 32768 /  50% / \
                      -18.06 dB\n        balance 0.00\n";
        assert_eq!(level(volume), Some(0.5));
        assert_eq!(level("Volume: mono: 98304 / 150% / 10.57 dB"), Some(1.5));
        assert_eq!(level("garbage"), None);
        assert!(is_output_change("Event 'change' on sink #56"));
        assert!(!is_output_change("Event 'change' on sink-input #120"));
        assert!(!is_output_change("Event 'new' on sink #56"));
        assert!(is_other_outputs("Event 'new' on sink #56"));
        assert!(!is_other_outputs("Event 'new' on sink-input #56"));
    }
}
