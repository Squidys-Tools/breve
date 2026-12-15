//! Other processes: waiting for one, and which exe it runs.

use std::io;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::thread;
use std::time::Duration;

use super::HWND;

/// Until `/proc/<pid>` is gone.
pub fn wait_for_exit(pid: u32) {
    while alive(pid) {
        thread::sleep(Duration::from_millis(100));
    }
}

fn alive(pid: u32) -> bool {
    PathBuf::from(format!("/proc/{pid}")).exists()
}

pub fn window_exe(_window: HWND) -> Option<PathBuf> {
    None
}

/// Starting a tool that works while the user carries on.
pub trait Background {
    /// Start it niced, so the rest of the machine doesn't stutter.
    fn spawn_in_background(&mut self) -> io::Result<Child>;
}

impl Background for Command {
    fn spawn_in_background(&mut self) -> io::Result<Child> {
        // SAFETY: `nice` is async-signal-safe, as a `pre_exec` hook must be.
        unsafe {
            self.pre_exec(|| {
                libc::nice(10);
                Ok(())
            })
        }
        .spawn()
    }
}
