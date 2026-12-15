// A release build is a GUI app: a console window would take the focus at launch. Debug keeps it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod app_icon;
#[cfg(windows)]
mod archive;
#[cfg(windows)]
mod autostart;
#[cfg(windows)]
mod backdrop;
#[cfg(windows)]
mod booking;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod command;
#[cfg(windows)]
mod config;
#[cfg(windows)]
mod forward;
#[cfg(windows)]
mod frame;
#[cfg(windows)]
mod glance;
#[cfg(windows)]
mod headset;
#[cfg(windows)]
mod hud;
#[cfg(windows)]
mod icon;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod install;
#[cfg(windows)]
mod island;
#[cfg(windows)]
mod kits;
#[cfg(windows)]
mod launcher;
#[cfg(windows)]
mod log;
#[cfg(windows)]
mod look;
#[cfg(windows)]
mod migrate;
#[cfg(windows)]
mod new_folder;
#[cfg(windows)]
mod now_playing;
#[cfg(windows)]
#[path = "win32/mod.rs"]
mod os;
#[cfg(windows)]
mod quick_convert;
#[cfg(windows)]
mod ring;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod stash;
#[cfg(windows)]
mod state;
#[cfg(windows)]
mod transform;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod welcome;

#[cfg(windows)]
use crate::frame::Mode;
#[cfg(windows)]
use crate::island::Island;
#[cfg(windows)]
use crate::log::log;

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("breve runs on Windows only for now.");
    std::process::ExitCode::FAILURE
}
