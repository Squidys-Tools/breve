// A release build is a GUI app: a console window would take the focus at launch. Debug keeps it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod action_panel;
mod app;
mod app_icon;
mod archive;
mod arrange;
#[cfg(windows)]
mod autostart;
#[cfg(target_os = "linux")]
#[path = "linux/autostart.rs"]
mod autostart;
#[cfg(windows)]
mod backdrop;
#[cfg(target_os = "linux")]
#[path = "linux/backdrop/mod.rs"]
mod backdrop;
mod booking;
mod clipboard;
mod command;
mod config;
mod exe;
mod file_search;
mod flip;
mod forward;
mod frame;
mod glance;
mod gone;
mod headset;
mod hud;
mod icon;
mod icons;
#[cfg(windows)]
mod install;
#[cfg(target_os = "linux")]
#[path = "linux/install.rs"]
mod install;
mod island;
mod kit_shortcut;
mod kits;
mod launcher;
mod localsend;
#[cfg(target_os = "linux")]
mod lock;
mod log;
mod look;
#[cfg(windows)]
mod migrate;
#[cfg(target_os = "linux")]
#[path = "linux/migrate.rs"]
mod migrate;
mod new_folder;
mod now_playing;
#[cfg(windows)]
#[path = "win32/mod.rs"]
mod os;
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod os;
mod picker;
mod quick_convert;
mod reveal;
mod ring;
mod settings;
mod sheen;
mod slider;
mod snippets;
mod stash;
mod state;
mod switcher;
mod transform;
mod tray;
mod update;
mod veil;
mod welcome;

use crate::frame::Mode;
use crate::island::Island;
use crate::log::log;

fn main() {
    app::run();
}
