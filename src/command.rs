//! Commands: what a person does from the tray icon, its menu and the open notch's capsule,
//! by name, so a script or an agent can do it too. `breve --do <command>` hands one to the
//! running breve through its inbox (`os::inbox`), which does what the same click does.

use std::ffi::OsString;
use std::path::PathBuf;

use gpui::Context;

use crate::hud::Tap;
use crate::island::chip::send_with_blip;
use crate::kits::{camera, copy_text, cutout, magnify, spotless};
use crate::launcher::palette::{Turn, turn_to};
use crate::log::LogErr;
use crate::settings::Setting;
use crate::tray::{self, TrayEvent};
use crate::{Island, Mode, localsend, log, os, quick_convert, snippets};
use model::open_cause::OpenCause;
use model::pager::Page;

/// `--do`'s exit codes, for a script to tell what happened.
const DONE: i32 = 0;
const NOT_RUNNING: i32 = 1;
const UNKNOWN: i32 = 2;

const QUICK_CONVERT: &str = "quick-convert";
const LOCALSEND: &str = "localsend";
const BLIP: &str = "blip";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// Open the notch, as a click on it does, and turn to `page` if there is one.
    Open(Option<Page>),
    /// Fold the open notch away, as Escape does.
    Fold,
    /// Save the setting as `on`, then tell the island, as the settings page does.
    Set(Setting, bool),
    /// A line of the tray icon's menu, or a click on the icon.
    Tray(TrayEvent),
    /// Open the app launcher.
    Launcher,
    /// Open the emoji picker.
    Emoji,
    /// Open the launcher on the calculator's history.
    CalculatorHistory,
    /// Open the launcher on the snippets.
    Snippets,
    /// Open the launcher on the files.
    Files,
    /// Open the launcher on a new snippet's form.
    NewSnippet,
    /// Ask for a file of snippets to add.
    ImportSnippets,
    /// Ask where to write every snippet to.
    ExportSnippets,
    /// Open the clipboard palette.
    Clipboard,
    /// Open the window switcher, or step it if it is open; `back` as Shift+Tab does.
    Switcher { back: bool },
    /// Put Magnify's glass up, or away if it is up.
    Magnify,
    /// Switch the sound to the output that played last, or, sent again at once, to the next.
    Sound,
    /// Hold the screen still to copy text from it, or let it go if it is held.
    CopyText,
    /// Lock the keyboard with Spotless, for the minutes it is set to.
    Spotless,
    /// Put the Camera kit's picture up in the open notch, or away if it is up.
    Camera,
    /// Ask for pictures to remove the background of.
    Cutout,
    /// Open Quick convert's menu for these files, or for what its shortcut takes if there are none.
    QuickConvert(Vec<PathBuf>),
    /// Open the LocalSend panel to send these files.
    LocalSend(Vec<PathBuf>),
    /// Hand these files to Blip.
    Blip(Vec<PathBuf>),
}

impl Command {
    /// Whether applying it opens a window meant to take the foreground itself.
    pub(crate) fn opens_focused_window(&self) -> bool {
        match self {
            Command::Launcher
            | Command::Emoji
            | Command::CalculatorHistory
            | Command::Snippets
            | Command::Files
            | Command::NewSnippet
            | Command::Clipboard
            | Command::Magnify
            | Command::QuickConvert(_)
            | Command::LocalSend(_)
            | Command::Blip(_) => true,
            Command::Open(_)
            | Command::Fold
            | Command::Set(_, _)
            | Command::Tray(_)
            | Command::ImportSnippets
            | Command::ExportSnippets
            | Command::Switcher { .. }
            | Command::Sound
            // It gives the keyboard back itself, to the window in front as it starts.
            | Command::CopyText
            | Command::Spotless
            | Command::Camera
            | Command::Cutout => false,
        }
    }

    /// The command spelled by `words`, the first being its name.
    pub(crate) fn parse(words: &[String]) -> Option<Command> {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let command = match words.as_slice() {
            ["open"] => Command::Open(None),
            ["open", page] => Command::Open(Some(page_named(page)?)),
            ["fold"] => Command::Fold,
            ["toggle"] => Command::Tray(TrayEvent::Toggle),
            ["clear-ledge"] => Command::Tray(TrayEvent::ClearLedge),
            ["stash"] => Command::Tray(TrayEvent::ShowStash),
            ["player"] => Command::Tray(TrayEvent::Player),
            ["store"] => Command::Tray(TrayEvent::OpenStore),
            ["add-headset"] => Command::Tray(TrayEvent::AddHeadset),
            ["quit"] => Command::Tray(TrayEvent::Quit),
            ["check-updates"] => Command::Tray(TrayEvent::CheckUpdates),
            ["update"] => Command::Tray(TrayEvent::Update),
            ["lock"] => Command::Tray(TrayEvent::Lock),
            ["launcher"] => Command::Launcher,
            ["emoji"] => Command::Emoji,
            ["calculator-history"] => Command::CalculatorHistory,
            ["snippets"] => Command::Snippets,
            ["files"] => Command::Files,
            ["new-snippet"] => Command::NewSnippet,
            ["import-snippets"] => Command::ImportSnippets,
            ["export-snippets"] => Command::ExportSnippets,
            ["clipboard"] => Command::Clipboard,
            ["switcher"] => Command::Switcher { back: false },
            ["switcher", "back"] => Command::Switcher { back: true },
            ["sound"] => Command::Sound,
            ["magnify"] => Command::Magnify,
            ["copy-text"] => Command::CopyText,
            ["spotless"] => Command::Spotless,
            ["camera"] => Command::Camera,
            ["cutout"] => Command::Cutout,
            [QUICK_CONVERT, files @ ..] => {
                Command::QuickConvert(files.iter().map(PathBuf::from).collect())
            }
            [LOCALSEND, files @ ..] if !files.is_empty() => {
                Command::LocalSend(files.iter().map(PathBuf::from).collect())
            }
            [BLIP, files @ ..] if !files.is_empty() => {
                Command::Blip(files.iter().map(PathBuf::from).collect())
            }
            ["set", setting, value] => {
                let setting = Setting::ALL.into_iter().find(|s| s.id() == *setting)?;
                let on = match *value {
                    "on" => true,
                    "off" => false,
                    _ => return None,
                };
                Command::Set(setting, on)
            }
            _ => return None,
        };
        Some(command)
    }

    pub(crate) fn apply(self, island: &mut Island, cx: &mut Context<Island>) {
        match self {
            // The pages *Show ledge* and *Settings…* open on go through the menu's own events.
            Command::Open(Some(Page::Ledge)) => island.on_tray(TrayEvent::Show, cx),
            Command::Open(Some(Page::Settings)) => island.on_tray(TrayEvent::OpenSettings, cx),
            Command::Open(page) => {
                island.open_tray(OpenCause::Opened, cx);
                if let Some(page) = page {
                    island.turn_to(page, cx);
                }
            }
            Command::Fold if island.mode == Mode::Open => island.fold(cx),
            Command::Fold => {}
            Command::Set(setting, on) => match setting.set(on) {
                Ok(()) => island.on_tray(TrayEvent::Setting(setting, on), cx),
                Err(err) => log(&format!("could not change {}: {err}", setting.label())),
            },
            // The menu leaves *Show stash* out when it is empty: an empty stash would stay up.
            Command::Tray(TrayEvent::ShowStash) if tray::stash_count() == 0 => {}
            Command::Tray(event) => island.on_tray(event, cx),
            Command::Launcher => {
                let previous = os::foreground_window().0 as usize;
                cx.defer(move |cx| crate::launcher::palette::show(cx, previous));
            }
            Command::Emoji if island.kits.is_on("emoji") => {
                let previous = os::foreground_window().0 as usize;
                cx.defer(move |cx| crate::launcher::palette::show_emoji(cx, previous));
            }
            Command::Emoji => log("emoji command ignored: its kit is off"),
            Command::CalculatorHistory => {
                let previous = os::foreground_window().0 as usize;
                cx.defer(move |cx| turn_to(cx, previous, Turn::History));
            }
            Command::Snippets => {
                let previous = os::foreground_window().0 as usize;
                cx.defer(move |cx| turn_to(cx, previous, Turn::Snippets(None)));
            }
            Command::Files => {
                let previous = os::foreground_window().0 as usize;
                cx.defer(move |cx| turn_to(cx, previous, Turn::Files(String::new())));
            }
            Command::NewSnippet => {
                let previous = os::foreground_window().0 as usize;
                cx.defer(move |cx| turn_to(cx, previous, Turn::NewSnippet));
            }
            Command::ImportSnippets => {
                snippets::import(os::foreground_window().0 as usize, cx);
            }
            Command::ExportSnippets => {
                snippets::export(os::foreground_window().0 as usize, cx);
            }
            Command::Clipboard if crate::clipboard::is_enabled() => {
                let previous = os::foreground_window().0 as usize;
                island.on_tray(TrayEvent::Clipboard(previous), cx);
            }
            Command::Clipboard => log("clipboard command ignored: clipboard history is off"),
            Command::Switcher { back } if island.kits.is_on("switcher") => {
                os::switcher::asked(back);
            }
            Command::Switcher { .. } => log("switcher command ignored: its kit is off"),
            Command::Sound => {
                island.update_hud(cx, |hud, mode, cx| hud.tap(Tap::Paused, mode, cx));
            }
            Command::Magnify if island.kits.is_on("magnify") => {
                island.update_kit(cx, |magnify: &mut magnify::State, _, cx| {
                    magnify.toggle(cx);
                    None
                });
            }
            Command::Magnify => log("magnify command ignored: its kit is off"),
            Command::CopyText if island.kits.is_on("copytext") => {
                island.update_kit(cx, |copy: &mut copy_text::State, _, cx| {
                    copy.ask(cx);
                    None
                });
            }
            Command::CopyText => log("copy-text command ignored: its kit is off"),
            Command::Spotless if island.kits.is_on("spotless") => {
                island.update_kit(cx, |spotless: &mut spotless::State, _, cx| {
                    spotless.start(cx);
                    None
                });
            }
            Command::Spotless => log("spotless command ignored: its kit is off"),
            Command::Camera if island.kits.is_on("camera") => {
                island.update_kit(cx, |camera: &mut camera::State, _, cx| camera.toggle(cx));
            }
            Command::Camera => log("camera command ignored: its kit is off"),
            Command::Cutout if island.kits.is_on("cutout") => cutout::State::pick(cx),
            Command::Cutout => log("cutout command ignored: its kit is off"),
            Command::QuickConvert(files) if quick_convert::is_enabled() => {
                quick_convert::ask(files);
            }
            Command::QuickConvert(_) => log("quick-convert command ignored: it is off"),
            Command::LocalSend(files) => cx.defer(move |cx| localsend::open(cx, files)),
            Command::Blip(files) => send_with_blip(files),
        }
    }
}

fn page_named(name: &str) -> Option<Page> {
    Page::ALL.into_iter().find(|page| page_name(*page) == name)
}

fn page_name(page: Page) -> &'static str {
    match page {
        Page::Home => "home",
        Page::Ledge => "ledge",
        Page::Kits => "kits",
        Page::Settings => "settings",
    }
}

/// `breve --do <command>`: hand the command in `args` to the breve running this exe. The exit
/// code says whether it was taken.
pub(crate) fn run(args: impl Iterator<Item = OsString>) -> i32 {
    let mut words: Vec<String> = args.map(|arg| arg.to_string_lossy().into_owned()).collect();
    if let [name, files @ ..] = words.as_mut_slice()
        && [QUICK_CONVERT, LOCALSEND, BLIP].contains(&name.as_str())
    {
        // The running breve is in another folder.
        for file in files {
            if let Some(path) = std::path::absolute(&*file).log_err() {
                *file = path.to_string_lossy().into_owned();
            }
        }
    }
    if Command::parse(&words).is_none() {
        eprintln!("breve: no such command: {}", words.join(" "));
        return UNKNOWN;
    }
    if os::inbox::command(&words) {
        DONE
    } else {
        eprintln!("breve: no breve running this exe took the command");
        NOT_RUNNING
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Option<Command> {
        let words: Vec<String> = line.split_whitespace().map(String::from).collect();
        Command::parse(&words)
    }

    #[test]
    fn commands_parse_by_name() {
        assert_eq!(parse("open"), Some(Command::Open(None)));
        assert_eq!(parse("open kits"), Some(Command::Open(Some(Page::Kits))));
        assert_eq!(parse("fold"), Some(Command::Fold));
        assert_eq!(parse("launcher"), Some(Command::Launcher));
        assert_eq!(parse("emoji"), Some(Command::Emoji));
        assert_eq!(
            parse("calculator-history"),
            Some(Command::CalculatorHistory)
        );
        assert_eq!(parse("snippets"), Some(Command::Snippets));
        assert_eq!(parse("files"), Some(Command::Files));
        assert_eq!(parse("new-snippet"), Some(Command::NewSnippet));
        assert_eq!(parse("clipboard"), Some(Command::Clipboard));
        assert_eq!(parse("switcher"), Some(Command::Switcher { back: false }));
        assert_eq!(
            parse("switcher back"),
            Some(Command::Switcher { back: true })
        );
        assert_eq!(parse("magnify"), Some(Command::Magnify));
        assert_eq!(parse("copy-text"), Some(Command::CopyText));
        assert_eq!(parse("spotless"), Some(Command::Spotless));
        assert_eq!(parse("camera"), Some(Command::Camera));
        assert_eq!(parse("cutout"), Some(Command::Cutout));
        assert_eq!(
            parse("quick-convert"),
            Some(Command::QuickConvert(Vec::new()))
        );
        assert_eq!(
            parse("quick-convert /a.png /b.png"),
            Some(Command::QuickConvert(vec![
                "/a.png".into(),
                "/b.png".into()
            ]))
        );
        assert_eq!(
            parse("localsend /a.png"),
            Some(Command::LocalSend(vec!["/a.png".into()]))
        );
        assert_eq!(
            parse("blip /a.png"),
            Some(Command::Blip(vec!["/a.png".into()]))
        );
        assert_eq!(
            parse("clear-ledge"),
            Some(Command::Tray(TrayEvent::ClearLedge))
        );
        assert_eq!(
            parse("add-headset"),
            Some(Command::Tray(TrayEvent::AddHeadset))
        );
        assert_eq!(
            parse("set black on"),
            Some(Command::Set(Setting::Black, true))
        );
        assert_eq!(
            parse("set quick-convert off"),
            Some(Command::Set(Setting::QuickConvert, false))
        );
        for bad in [
            "",
            "opn",
            "open nowhere",
            "set black",
            "set black maybe",
            "fold now",
            "localsend",
            "blip",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn every_page_and_setting_has_a_name_of_its_own() {
        for page in Page::ALL {
            assert_eq!(page_named(page_name(page)), Some(page));
        }
        for setting in Setting::ALL {
            let on = format!("set {} on", setting.id());
            assert_eq!(parse(&on), Some(Command::Set(setting, true)));
        }
    }
}
