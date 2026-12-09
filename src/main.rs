// A release build is a GUI app: a console window would take the focus at launch. Debug keeps it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod app_icon;
mod archive;
mod autostart;
mod backdrop;
mod booking;
mod clipboard;
mod command;
mod config;
mod forward;
mod frame;
mod glance;
mod headset;
mod hud;
mod icon;
mod icons;
mod install;
mod island;
mod kits;
mod launcher;
mod log;
mod look;
mod migrate;
mod new_folder;
mod now_playing;
mod quick_convert;
mod ring;
mod screenshot;
mod settings;
mod stash;
mod state;
mod transform;
mod tray;
mod update;
mod welcome;
mod win32;

use crate::frame::Mode;
use crate::island::Island;
use crate::log::log;

fn main() {
    app::run();
}
