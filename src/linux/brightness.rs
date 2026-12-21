//! The screen's brightness, for the HUD: the backlight's `actual_brightness` in sysfs. The kernel
//! wakes a `poll` on it whenever the brightness is set (the keys, the desktop's slider,
//! `brightnessctl`), so a thread of its own waits there; nothing polls on a timer. A desktop
//! without a backlight (an external monitor alone) has nothing to watch.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use crate::log::{LogErr, log};

const BACKLIGHTS: &str = "/sys/class/backlight";

/// Report each change of brightness, in percent, to `report`.
pub fn watch(report: impl Fn(u8) + Send + 'static) {
    let Some(device) = backlight(Path::new(BACKLIGHTS)) else {
        return log("no backlight: no brightness HUD");
    };
    let spawned = std::thread::Builder::new()
        .name("breve-brightness".into())
        .spawn(move || {
            if let Err(why) = run(&device, &report) {
                log(&format!("no brightness events ({why})"));
            }
        });
    spawned.log_err();
}

fn run(device: &Path, report: &dyn Fn(u8)) -> io::Result<()> {
    let max: u32 = number(&mut File::open(device.join("max_brightness"))?)?;
    let mut actual = File::open(device.join("actual_brightness"))?;
    // The first reading is where the brightness starts, not a change to show.
    let mut last = percent(number(&mut actual)?, max);
    loop {
        let mut wait = libc::pollfd {
            fd: actual.as_raw_fd(),
            events: libc::POLLPRI | libc::POLLERR,
            revents: 0,
        };
        // SAFETY: one valid pollfd for the call.
        if unsafe { libc::poll(&mut wait, 1, -1) } < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        actual.seek(SeekFrom::Start(0))?;
        let now = percent(number(&mut actual)?, max);
        if now != last {
            report(now);
            last = now;
        }
    }
}

fn number(file: &mut File) -> io::Result<u32> {
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    text.trim()
        .parse()
        .map_err(|_| io::Error::other(format!("not a number: {text:?}")))
}

fn percent(value: u32, max: u32) -> u8 {
    if max == 0 {
        return 0;
    }
    (u64::from(value.min(max)) * 100 / u64::from(max)) as u8
}

/// The backlight the desktop would drive, by the kernel's own preference: the firmware's
/// interface, then the platform's, then the GPU's raw one.
fn backlight(root: &Path) -> Option<PathBuf> {
    let mut found: Vec<(usize, PathBuf)> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let kind = std::fs::read_to_string(path.join("type")).ok()?;
            let rank = ["firmware", "platform", "raw"]
                .iter()
                .position(|known| *known == kind.trim())?;
            Some((rank, path))
        })
        .collect();
    found.sort();
    found.into_iter().next().map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_firmware_backlight_wins_and_percent_rounds_down() {
        let root = std::env::temp_dir().join(format!("breve-backlight-{}", std::process::id()));
        for (name, kind) in [("intel_backlight", "raw"), ("acpi_video0", "firmware")] {
            std::fs::create_dir_all(root.join(name)).unwrap();
            std::fs::write(root.join(name).join("type"), format!("{kind}\n")).unwrap();
        }
        assert_eq!(backlight(&root), Some(root.join("acpi_video0")));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(percent(937, 1874), 50);
        assert_eq!(percent(19393, 19393), 100);
        assert_eq!(percent(5, 0), 0);
    }
}
