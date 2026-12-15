//! Other processes: which exe one runs, and waiting on one.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};

use windows::Win32::Foundation::{CloseHandle, HWND, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    INFINITE, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::core::PWSTR;

use crate::log::LogErr;

/// Block until process `pid` has exited. A process already gone returns at once.
pub fn wait_for_exit(pid: u32) {
    wait_for_exit_within(pid, INFINITE);
}

/// Block until process `pid` has exited or `ms` passes; true if it exited. A migration waits
/// on a process that never asked to leave, so it gives up rather than block a launch.
pub fn wait_for_exit_within(pid: u32, ms: u32) -> bool {
    let Ok(process) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        return true;
    };
    unsafe {
        let exited = WaitForSingleObject(process, ms) == WAIT_OBJECT_0;
        CloseHandle(process).log_err();
        exited
    }
}

/// The exe of process `pid`, or `None` if it is gone or out of reach.
pub fn exe_of(pid: u32) -> Option<PathBuf> {
    if pid == 0 {
        return None;
    }
    // SAFETY: the handle is closed before returning; the buffer outlives the call.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let named = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        CloseHandle(process).log_err();
        named.ok()?;
        Some(PathBuf::from(OsString::from_wide(&buf[..len as usize])))
    }
}

/// The exe of the process that made `window`.
pub fn window_exe(window: HWND) -> Option<PathBuf> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    exe_of(pid)
}

/// Starting a tool that works while the user carries on.
pub trait Background {
    /// Start it without a window, below normal priority so the rest of the PC doesn't stutter.
    fn spawn_in_background(&mut self) -> io::Result<Child>;
}

impl Background for Command {
    fn spawn_in_background(&mut self) -> io::Result<Child> {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        self.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
            .spawn()
    }
}
