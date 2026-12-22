//! The settings page, the open notch's last: its sections down the left, the chosen one's rows on the
//! right. The Kit Store is one of them (`store`). It reads what it shows when it is turned to, and changes things through
//! `Island::update_settings`.

use gpui::{Context, Div, FontWeight, MouseButton, div, prelude::*, px, rgb, rgba};

use super::about::about;
use super::controls::{
    LINE, PAD_Y, button, dot, grid, keep_press, pressable, row, segments, switch,
};
use super::files::{FilesPage, HEIGHT as FILES_HEIGHT};
use super::lock::HEIGHT as LOCK_HEIGHT;
#[cfg(target_os = "linux")]
use super::lock::LockPage;
use super::shortcuts::Shortcuts;
use super::store::{self, Store};
use crate::kits::{CATALOG, options};
use crate::localsend::receive;
use crate::os::hotkey::Slot;
use crate::settings::Setting;
use crate::{Island, app_icon, clipboard, config, kits, os, sheen, snippets, update};
use model::glass::Material;
use model::icon_choice::Choice;
use model::kit_options::Values;
use model::kits::Lineup;
use model::snippets::expand::When;

/// The page's least width; its height is the open notch's.
pub const WIDTH: f32 = 620.0;

const NAV_WIDTH: f32 = 92.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Notch,
    Store,
    Clipboard,
    /// The launcher's file search.
    Files,
    /// The lock screen's (Linux).
    Lock,
    General,
    About,
}

impl Section {
    #[cfg(target_os = "linux")]
    const ALL: [Section; 7] = [
        Section::Notch,
        Section::Store,
        Section::Clipboard,
        Section::Files,
        Section::Lock,
        Section::General,
        Section::About,
    ];
    #[cfg(not(target_os = "linux"))]
    const ALL: [Section; 6] = [
        Section::Notch,
        Section::Store,
        Section::Clipboard,
        Section::Files,
        Section::General,
        Section::About,
    ];

    fn label(self) -> &'static str {
        match self {
            Section::Notch => "Notch",
            Section::Store => "Store",
            Section::Clipboard => "Clipboard",
            Section::Files => "Files",
            Section::Lock => "Lock",
            Section::General => "General",
            Section::About => "About",
        }
    }
}

/// What a change asks of the island, once it is saved.
pub enum Effect {
    Setting(Setting, bool),
    Lineup(Lineup),
    /// Kit `at` (its place in the catalog) was set to these.
    Options(usize, Values),
    /// The lock screen's file dialog should open (Linux).
    #[cfg(target_os = "linux")]
    PickFile,
    /// The dialog for a folder to search should open.
    PickFolder,
    /// The places searched changed, or should be read again.
    ReadFiles,
    /// The page wants another height: the open notch springs to it.
    Refit,
    Redraw,
}

pub struct State {
    section: Section,
    on: [bool; Setting::ALL.len()],
    keep_days: u32,
    expand: When,
    icon: Choice,
    pub(super) lineup: Lineup,
    /// Each kit's options, in the catalog's order.
    pub(super) options: Vec<Values>,
    pub(super) store: Store,
    pub(super) shortcuts: Shortcuts,
    pub(super) files: FilesPage,
    #[cfg(target_os = "linux")]
    pub(super) lock: LockPage,
}

impl Default for State {
    fn default() -> Self {
        Self {
            section: Section::Notch,
            on: [false; Setting::ALL.len()],
            keep_days: clipboard::DEFAULT_DAYS,
            expand: When::default(),
            icon: Choice::Auto,
            lineup: Lineup::new([]),
            options: Vec::new(),
            store: Store::default(),
            shortcuts: Shortcuts::default(),
            files: FilesPage::default(),
            #[cfg(target_os = "linux")]
            lock: LockPage::default(),
        }
    }
}

impl State {
    /// Read what the page shows from where it is kept: on turning to it, and after a change made
    /// elsewhere (the menu).
    pub fn reload(&mut self) {
        self.on = Setting::ALL.map(Setting::is_on);
        self.keep_days = clipboard::keep_days();
        self.expand = snippets::when();
        self.icon = app_icon::choice();
        self.lineup = kits::saved();
        self.options = CATALOG.iter().map(options::saved).collect();
        self.reload_shortcuts();
        self.reload_files();
        self.reload_lock();
    }

    /// The page was turned to: what it shows is read again, and the Store's rows come in.
    pub fn shown(&mut self) {
        self.reload();
        if self.section == Section::Store {
            self.store.shown();
        }
    }

    pub fn show(&mut self, section: Section) -> Option<Effect> {
        let before = self.height(0.0);
        if section == Section::Store && self.section != section {
            self.store.shown();
        }
        self.section = section;
        Some(match self.height(0.0) == before {
            true => Effect::Redraw,
            false => Effect::Refit,
        })
    }

    /// Turn to the Store's list of kits.
    pub fn open_store(&mut self) {
        self.section = Section::Store;
        self.store.shown();
    }

    /// The page's height, over an open notch `tray` tall.
    pub fn height(&self, tray: f32) -> f32 {
        match self.section {
            Section::Store => store::HEIGHT,
            Section::Lock => LOCK_HEIGHT,
            Section::Files => FILES_HEIGHT,
            Section::General => tray.max(nav_height()).max(self.general_height()),
            Section::Notch | Section::Clipboard | Section::About => tray.max(nav_height()),
        }
    }

    /// Advance the page's motion; true while any of it still moves.
    pub fn step(&mut self, dt: f32) -> bool {
        self.store.step(dt) | self.files.scroll.step(dt)
    }

    fn is_on(&self, setting: Setting) -> bool {
        (Setting::ALL.iter().position(|s| *s == setting)).is_some_and(|at| self.on[at])
    }

    fn toggle(&mut self, setting: Setting) -> Option<Effect> {
        let on = setting.toggle()?;
        if let Some(at) = Setting::ALL.iter().position(|s| *s == setting) {
            self.on[at] = on;
        }
        Some(Effect::Setting(setting, on))
    }

    fn keep(&mut self, days: u32) -> Option<Effect> {
        match clipboard::set_keep_days(days) {
            Ok(()) => self.keep_days = days,
            Err(err) => eprintln!("breve: could not change how long history is kept: {err}"),
        }
        Some(Effect::Redraw)
    }

    fn expand_when(&mut self, when: When) -> Option<Effect> {
        match snippets::set_when(when) {
            Ok(()) => self.expand = when,
            Err(err) => eprintln!("breve: could not change when snippets expand: {err}"),
        }
        Some(Effect::Redraw)
    }

    fn choose_icon(&mut self, icon: Choice) -> Option<Effect> {
        match app_icon::set_choice(icon) {
            Ok(()) => self.icon = icon,
            Err(err) => eprintln!("breve: could not change the app icon: {err}"),
        }
        Some(Effect::Redraw)
    }

    /// Change the lineup and save it. `BREVE_NO_KITS` keeps it empty and unsaved.
    pub(super) fn change_lineup(&mut self, change: impl FnOnce(&mut Lineup)) -> Option<Effect> {
        if config::get().no_kits {
            return None;
        }
        let mut lineup = self.lineup.clone();
        change(&mut lineup);
        if let Err(err) = kits::save(&lineup) {
            eprintln!("breve: could not change the kits: {err}");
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
            Section::Files => self.files_page(cx),
            Section::Lock => self.lock_page(cx),
            Section::About => about(cx),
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
            .px(px(8.0))
            .py(px(3.0))
            .line_height(px(16.0))
            .rounded(px(9.0))
            .font_weight(FontWeight::SEMIBOLD)
            .map(|item| match current {
                true => sheen::face(item),
                // The chosen item's rim, unseen, so choosing one moves nothing.
                false => item
                    .border_1()
                    .border_color(rgba(0x00000000))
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

    fn other_shortcuts(&self) -> impl Iterator<Item = (Slot, &'static str)> {
        [
            (Slot::Launcher, None, "App launcher"),
            (Slot::Emoji, Some("emoji"), "Emoji picker"),
            (Slot::Magnify, Some("magnify"), "Magnify"),
            (Slot::CopyText, Some("copytext"), "Copy text"),
        ]
        .into_iter()
        .filter(|(_, kit, _)| kit.is_none_or(|kit| self.lineup.contains(kit)))
        .map(|(slot, _, label)| (slot, label))
    }

    /// What General's rows need, so the last ones are never cut off.
    fn general_height(&self) -> f32 {
        // When snippets expand, the app icon and Quit.
        const OWN: usize = 3;
        let switches = Setting::ALL
            .into_iter()
            .filter(|setting| setting.section() == Section::General && setting.is_available());
        let shortcuts = match Setting::QuickConvert.is_available() {
            true => self.other_shortcuts().count(),
            false => 0,
        };
        let lines = (switches.count() + shortcuts + OWN).div_ceil(2);
        lines as f32 * LINE + 2.0 * PAD_Y
    }

    /// The section's switches, two to a line, and General's Quit after them.
    fn switch_grid(&self, cx: &mut Context<Island>) -> Div {
        let section = self.section;
        let mut rows: Vec<Div> = Vec::new();
        for setting in Setting::ALL {
            if setting.section() != section || !setting.is_available() {
                continue;
            }
            rows.push(self.switch_row(setting, cx));
            if section == Section::General && setting == Setting::QuickConvert {
                // The launcher's shortcut and those of the kits that are on, beside Quick convert's.
                for (slot, label) in self.other_shortcuts() {
                    rows.push(row(
                        label,
                        self.shortcut_line(slot, true),
                        self.shortcut_button(slot, cx),
                    ));
                }
            }
        }
        if section == Section::General {
            let choices = [
                (When::AtOnce, "At once"),
                (When::AfterDelimiter, "After space"),
            ]
            .map(|(when, label)| (when, label.into()));
            let when = segments(
                "snippets-when",
                choices,
                self.expand,
                cx,
                State::expand_when,
            );
            rows.push(row("Expand", "As you type", when));
            let choices = Choice::ALL.map(|icon| (icon, icon.label().into()));
            let icon = segments("app-icon", choices, self.icon, cx, State::choose_icon);
            let description = match update::STAMP {
                Some(_) => "Auto follows the taskbar",
                None => "Blue in dev builds",
            };
            rows.push(row("App icon", description, icon));
            let quit = button("settings-quit", "Quit", false).on_click(|_, _, cx| {
                cx.stop_propagation();
                cx.quit();
            });
            rows.push(row("Quit Breve", "Until you start it again", quit));
        }
        grid(rows)
    }

    pub(super) fn switch_row(&self, setting: Setting, cx: &mut Context<Island>) -> Div {
        let on = self.is_on(setting);
        if setting == Setting::Frosted {
            // An on/off setting underneath, offered as the choice between two glasses.
            let current = if on {
                Material::Frosted
            } else {
                Material::Clear
            };
            let choices = Material::ALL.map(|material| (material, material.label().into()));
            let choose = |state: &mut State, material| {
                let frosted = material == Material::Frosted;
                (frosted != state.is_on(Setting::Frosted))
                    .then(|| state.toggle(Setting::Frosted))
                    .flatten()
            };
            let glass = segments("glass", choices, current, cx, choose);
            return row(setting.label(), setting.description(), glass);
        }
        let toggle = pressable(div().id(("setting", setting as usize)), cx, move |state| {
            state.toggle(setting)
        });
        let (description, shortcut) = match setting {
            Setting::QuickConvert => (
                self.shortcut_line(Slot::QuickConvert, on),
                Some(self.shortcut_button(Slot::QuickConvert, cx)),
            ),
            _ => (setting.description().into(), None),
        };
        let control = (div().flex().items_center().gap(px(8.0)))
            .children(shortcut)
            .child(switch(on));
        div().child(toggle.child(row(setting.label(), description, control)))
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
            | Setting::Frosted
            | Setting::LiveGlass
            | Setting::OpenOnHover
            | Setting::VolumeHud
            | Setting::LockHud
            | Setting::Glance => Section::Notch,
            Setting::Clipboard => Section::Clipboard,
            Setting::Autostart
            | Setting::SendTo
            | Setting::QuickConvert
            | Setting::Snippets
            | Setting::Receive
            | Setting::Updates => Section::General,
            Setting::LockScreen => Section::Lock,
        }
    }

    /// The line under its label on the settings page.
    fn description(self) -> &'static str {
        match self {
            Setting::Black => "Plain black instead of glass",
            Setting::LiveGlass => "Glass follows the screen behind it",
            Setting::Frosted => "Frosted is easier to read",
            Setting::OpenOnHover => "Rest at the top to open it",
            Setting::Autostart => "Start Breve when you sign in",
            Setting::SendTo if cfg!(not(windows)) => "In the file manager's right-click menu",
            Setting::SendTo => "In Explorer's right-click menu",
            Setting::Clipboard => "Keep what you copy, to paste it again later",
            Setting::VolumeHud => "The volume keys' level, in the notch",
            Setting::LockHud => "Caps Lock and Num Lock, on or off",
            Setting::Glance => "Downloads, Bluetooth audio and timers",
            Setting::Updates => "Newer nightlies, installed on restart",
            Setting::QuickConvert => "A ring of conversions for Explorer's files",
            Setting::Snippets if !os::typing::works() => {
                "Not on this desktop, only in the launcher"
            }
            Setting::Snippets => "Type a keyword, get its text",
            Setting::Receive if receive::is_blocked() => "Not now: LocalSend itself is open",
            Setting::Receive => "From phones, with LocalSend",
            Setting::LockScreen => {
                "Lock with Breve when the system asks to, as loginctl lock-session does"
            }
        }
    }
}

/// What the section list needs, so a longer one is never cut off.
fn nav_height() -> f32 {
    const ITEM: f32 = 24.0;
    const GAP: f32 = 2.0;
    let count = Section::ALL.len() as f32;
    count * ITEM + (count - 1.0) * GAP + 2.0 * PAD_Y
}

fn days_label(days: u32) -> String {
    match days {
        0 => "Forever".into(),
        1 => "1 day".into(),
        n => format!("{n} days"),
    }
}
