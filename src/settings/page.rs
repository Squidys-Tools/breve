//! The settings page, the tray's last: its sections down the left, the chosen one's rows on the
//! right. The Droplet Store is one of them (`store`). It reads what it shows when it is turned to, and changes things through
//! `Island::update_settings`.

use gpui::{Context, Div, FontWeight, MouseButton, Stateful, div, prelude::*, px, rgb, rgba};

use super::about::about;
use super::controls::{PAD_Y, button, dot, grid, keep_press, pressable, row, segments, switch};
use super::store::{self, Store};
use crate::droplets::{CATALOG, options};
use crate::settings::Setting;
use crate::{Island, app_icon, clipboard, config, droplets, quick_convert, update, win32};
use model::droplet_options::Values;
use model::droplets::Lineup;
use model::hotkey::{DEFAULT, Heard, Hotkey, Recorded, Refused};
use model::icon_choice::Choice;

/// The page's least width; its height is the tray's.
pub const WIDTH: f32 = 620.0;

const NAV_WIDTH: f32 = 92.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Notch,
    Store,
    Clipboard,
    General,
    About,
}

impl Section {
    const ALL: [Section; 5] = [
        Section::Notch,
        Section::Store,
        Section::Clipboard,
        Section::General,
        Section::About,
    ];

    fn label(self) -> &'static str {
        match self {
            Section::Notch => "Notch",
            Section::Store => "Store",
            Section::Clipboard => "Clipboard",
            Section::General => "General",
            Section::About => "About",
        }
    }
}

/// What a change asks of the island, once it is saved.
pub enum Effect {
    Setting(Setting, bool),
    Lineup(Lineup),
    /// Droplet `at` (its place in the catalog) was set to these.
    Options(usize, Values),
    /// The page wants another height: the open tray springs to it.
    Refit,
    Redraw,
}

pub struct State {
    section: Section,
    on: [bool; Setting::ALL.len()],
    keep_days: u32,
    icon: Choice,
    pub(super) lineup: Lineup,
    /// Each droplet's options, in the catalog's order.
    pub(super) options: Vec<Values>,
    pub(super) store: Store,
    shortcut: Hotkey,
    /// Waiting for Quick convert's new shortcut to be pressed.
    recording: bool,
    refused: Option<Refused>,
    taken: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            section: Section::Notch,
            on: [false; Setting::ALL.len()],
            keep_days: clipboard::DEFAULT_DAYS,
            icon: Choice::Auto,
            lineup: Lineup::new([]),
            options: Vec::new(),
            store: Store::default(),
            shortcut: DEFAULT,
            recording: false,
            refused: None,
            taken: false,
        }
    }
}

impl State {
    /// Read what the page shows from where it is kept: on turning to it, and after a change made
    /// elsewhere (the menu).
    pub fn reload(&mut self) {
        self.on = Setting::ALL.map(Setting::is_on);
        self.keep_days = clipboard::keep_days();
        self.icon = app_icon::choice();
        self.lineup = droplets::saved();
        self.options = CATALOG.iter().map(options::saved).collect();
        self.shortcut = quick_convert::shortcut();
        self.taken = quick_convert::taken();
    }

    /// The page was turned to: what it shows is read again, and the Store's rows come in.
    pub fn shown(&mut self) {
        self.reload();
        if self.section == Section::Store {
            self.store.shown();
        }
    }

    pub fn show(&mut self, section: Section) -> Option<Effect> {
        let refit = (self.section == Section::Store) != (section == Section::Store);
        if section == Section::Store && self.section != section {
            self.store.shown();
        }
        self.section = section;
        Some(if refit { Effect::Refit } else { Effect::Redraw })
    }

    /// Turn to the Store's list of droplets.
    pub fn open_store(&mut self) {
        self.section = Section::Store;
        self.store.shown();
    }

    /// The page's height, over a tray `tray` tall: the Store's is taller, for its list.
    pub fn height(&self, tray: f32) -> f32 {
        match self.section {
            Section::Store => store::HEIGHT,
            Section::Notch | Section::Clipboard | Section::General | Section::About => tray,
        }
    }

    /// Advance the page's motion; true while any of it still moves.
    pub fn step(&mut self, dt: f32) -> bool {
        self.store.step(dt)
    }

    fn is_on(&self, setting: Setting) -> bool {
        (Setting::ALL.iter().position(|s| *s == setting)).is_some_and(|at| self.on[at])
    }

    fn toggle(&mut self, setting: Setting) -> Option<Effect> {
        let on = setting.toggle()?;
        if let Some(at) = Setting::ALL.iter().position(|s| *s == setting) {
            self.on[at] = on;
        }
        self.taken = quick_convert::taken();
        Some(Effect::Setting(setting, on))
    }

    fn record(&mut self) -> Option<Effect> {
        self.recording = !self.recording;
        self.refused = None;
        win32::hotkey::record(self.recording);
        Some(Effect::Redraw)
    }

    /// What the recording heard: a press it refused, or how it ended.
    pub fn heard(&mut self, heard: Heard) -> Option<Effect> {
        self.refused = heard.refused;
        match heard.recorded {
            Some(Recorded::Hotkey(hotkey)) => {
                self.recording = false;
                match quick_convert::set_shortcut(hotkey) {
                    Ok(()) => self.shortcut = hotkey,
                    Err(err) => {
                        eprintln!("topsy: could not change Quick convert's shortcut: {err}")
                    }
                }
                self.taken = quick_convert::taken();
            }
            Some(Recorded::Cancelled) => self.recording = false,
            None => {}
        }
        Some(Effect::Redraw)
    }

    /// Leaving the page ends a recording, so the keys go back to the app in front.
    pub fn stop_recording(&mut self) {
        if self.recording {
            self.recording = false;
            self.refused = None;
            win32::hotkey::record(false);
        }
    }

    fn keep(&mut self, days: u32) -> Option<Effect> {
        match clipboard::set_keep_days(days) {
            Ok(()) => self.keep_days = days,
            Err(err) => eprintln!("topsy: could not change how long history is kept: {err}"),
        }
        Some(Effect::Redraw)
    }

    fn choose_icon(&mut self, icon: Choice) -> Option<Effect> {
        match app_icon::set_choice(icon) {
            Ok(()) => self.icon = icon,
            Err(err) => eprintln!("topsy: could not change the app icon: {err}"),
        }
        Some(Effect::Redraw)
    }

    /// Change the lineup and save it. `TOPSY_NO_WIDGETS` keeps it empty and unsaved.
    pub(super) fn change_lineup(&mut self, change: impl FnOnce(&mut Lineup)) -> Option<Effect> {
        if config::get().no_widgets {
            return None;
        }
        let mut lineup = self.lineup.clone();
        change(&mut lineup);
        if let Err(err) = droplets::save(&lineup) {
            eprintln!("topsy: could not change the shelf widgets: {err}");
            return None;
        }
        self.lineup = lineup.clone();
        Some(Effect::Lineup(lineup))
    }

    /// The page, `height` tall.
    pub fn view(&self, height: f32, cx: &mut Context<Island>) -> Div {
        let content = match self.section {
            Section::Notch | Section::General => self.switch_grid(cx),
            Section::Store => self.store(cx),
            Section::Clipboard => self.clipboard(cx),
            Section::About => about(),
        };
        div()
            .w_full()
            .h(px(height))
            .flex()
            .gap(px(16.0))
            .py(px(PAD_Y))
            .pl(px(14.0))
            .pr(px(22.0))
            .text_size(px(12.0))
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .child(self.nav(cx))
            .child(div().flex_1().min_w_0().h_full().child(content))
    }

    fn nav(&self, cx: &mut Context<Island>) -> Div {
        let ready = update::ready().is_some();
        let items = Section::ALL.map(|section| {
            let current = section == self.section;
            pressable(
                div().id(("settings-section", section as usize)),
                cx,
                move |state| state.show(section),
            )
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(9.0))
            .py(px(4.0))
            .line_height(px(16.0))
            .rounded(px(9.0))
            .font_weight(FontWeight::SEMIBOLD)
            .map(|item| match current {
                true => item.bg(rgba(0xffffff24)),
                false => item
                    .text_color(rgba(0xffffff8c))
                    .hover(|item| item.text_color(rgb(0xffffff))),
            })
            .child(section.label())
            .children((section == Section::About && ready).then(dot))
        });
        div()
            .w(px(NAV_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(items)
    }

    /// The section's switches, two to a line, and General's Quit after them.
    fn switch_grid(&self, cx: &mut Context<Island>) -> Div {
        let section = self.section;
        let mut rows: Vec<Div> = (Setting::ALL.into_iter())
            .filter(|setting| setting.section() == section)
            .map(|setting| self.switch_row(setting, cx))
            .collect();
        if section == Section::General {
            let choices = Choice::ALL.map(|icon| (icon, icon.label().into()));
            let icon = segments("app-icon", choices, self.icon, cx, State::choose_icon);
            let description = match update::STAMP {
                Some(_) => "Auto matches the taskbar",
                None => "A development build is always blue",
            };
            rows.push(row("App icon", description, icon));
            let quit = button("settings-quit", "Quit", false).on_click(|_, _, cx| {
                cx.stop_propagation();
                cx.quit();
            });
            rows.push(row("Quit topsy", "Until you start it again", quit));
        }
        grid(rows)
    }

    fn switch_row(&self, setting: Setting, cx: &mut Context<Island>) -> Div {
        let on = self.is_on(setting);
        let toggle = pressable(div().id(("setting", setting as usize)), cx, move |state| {
            state.toggle(setting)
        });
        let (description, shortcut) = match setting {
            Setting::QuickConvert => (self.shortcut_line(on), Some(self.shortcut_button(cx))),
            _ => (setting.description(), None),
        };
        let control = (div().flex().items_center().gap(px(8.0)))
            .children(shortcut)
            .child(switch(on));
        div().child(toggle.child(row(&setting.label(), description, control)))
    }

    /// Quick convert's shortcut; a click records a new one.
    fn shortcut_button(&self, cx: &mut Context<Island>) -> Stateful<Div> {
        let label = match self.recording {
            true => "Press keys".into(),
            false => self.shortcut.to_string(),
        };
        pressable(
            button("quick-convert-shortcut", label, self.recording),
            cx,
            |state| state.record(),
        )
    }

    fn shortcut_line(&self, on: bool) -> &'static str {
        match (self.recording, self.refused) {
            (true, Some(refused)) => refused.message(),
            (true, None) => "Press the new shortcut, or Esc",
            (false, _) if on && self.taken => "Another app has this shortcut",
            (false, _) => Setting::QuickConvert.description(),
        }
    }

    fn clipboard(&self, cx: &mut Context<Island>) -> Div {
        let choices = clipboard::DAY_CHOICES.map(|days| (days, days_label(days).into()));
        let keep = segments("keep", choices, self.keep_days, cx, State::keep);
        let clear = button("settings-clear", "Clear", false).on_click(|_, _, cx| {
            cx.stop_propagation();
            clipboard::send(clipboard::Command::Clear);
        });
        div()
            .flex()
            .flex_col()
            .child(self.switch_row(Setting::Clipboard, cx))
            .child(row(
                "Keep history for",
                "Pinned entries are always kept",
                keep,
            ))
            .child(row(
                "Clear history",
                "Remove everything you haven't pinned",
                clear,
            ))
    }
}

impl Setting {
    /// The settings page's section that holds it.
    fn section(self) -> Section {
        match self {
            Setting::Black
            | Setting::LiveGlass
            | Setting::VolumeHud
            | Setting::LockHud
            | Setting::LiveActivities => Section::Notch,
            Setting::Clipboard => Section::Clipboard,
            Setting::Autostart
            | Setting::SendTo
            | Setting::Screenshots
            | Setting::QuickConvert
            | Setting::Updates => Section::General,
        }
    }

    /// The line under its label on the settings page.
    fn description(self) -> &'static str {
        match self {
            Setting::Black => "Plain black instead of glass",
            Setting::LiveGlass => "Glass follows the screen behind it",
            Setting::Autostart => "Start topsy when you sign in",
            Setting::SendTo => "In Explorer's right-click menu",
            Setting::Clipboard => "Keep what you copy, to paste it again later",
            Setting::Screenshots => "Win+Shift+S captures wait on the shelf",
            Setting::VolumeHud => "The volume keys' level, in the notch",
            Setting::LockHud => "Caps Lock and Num Lock, on or off",
            Setting::LiveActivities => "Downloads, Bluetooth audio and timers",
            Setting::Updates => "Newer nightlies, installed on restart",
            Setting::QuickConvert => "A ring of conversions for Explorer's files",
        }
    }
}

fn days_label(days: u32) -> String {
    match days {
        0 => "Forever".into(),
        1 => "1 day".into(),
        n => format!("{n} days"),
    }
}
