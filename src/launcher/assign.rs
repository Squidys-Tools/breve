//! The card that gives the launcher's selected entry an alias or a shortcut, where its actions
//! panel was. An alias is typed and saved with Enter. A shortcut is saved as it is pressed: on
//! Windows the hook that records for the settings page hears it, so even keys Windows or another
//! app acts on can be tried; on Linux the launcher hears it as any key.

use gpui::{
    AnyElement, App, Context, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, SharedString,
    Window, div, prelude::*, px, rgba,
};

use super::actions::LOOK;
use super::palette::{self, Palette};
use super::shortcuts::{self, Holder};
use super::store;
use super::view::{KEYCAP, MUTED, keycap};
use crate::action_panel;
use crate::clipboard::view::FAINT;
use crate::os::hotkey;
use model::hotkey::{Heard, Hotkey, Mods, Recorded, Refused};
use model::launcher::Entry;
use model::launcher::bindings::alias_of;

pub(super) struct Assign {
    pub(super) entry: Entry,
    given: Given,
}

enum Given {
    /// The alias as typed so far.
    Alias(String),
    Shortcut(Recording),
}

struct Recording {
    now: Option<Hotkey>,
    note: SharedString,
    /// Another entry's shortcut, pressed once: pressed again, it moves here.
    asked: Option<Hotkey>,
    /// The hook is listening. Once it has a shortcut it ends by itself, when the keys are up.
    listening: bool,
}

impl Recording {
    fn listen(&mut self) {
        self.listening = true;
        hotkey::record(true);
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        if self.listening {
            hotkey::record(false);
        }
    }
}

/// What the recording heard, if the launcher is what records; false if it isn't. It acts on it once
/// the update this is called from is over: registering a shortcut reads the island.
pub(crate) fn heard(heard: Heard, cx: &mut App) -> bool {
    let ours = palette::with_open(cx, |palette, _| palette.recording().is_some()) == Some(true);
    if ours {
        cx.defer(move |cx| {
            palette::with_open(cx, |palette, cx| palette.on_heard(heard, cx));
        });
    }
    ours
}

impl Palette {
    pub(super) fn assign_alias(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(at).cloned() else {
            return;
        };
        let alias = self.bindings.alias(&entry.id).unwrap_or_default();
        let given = Given::Alias(alias.to_owned());
        self.assign(Assign { entry, given }, at, cx);
    }

    pub(super) fn assign_shortcut(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(at).cloned() else {
            return;
        };
        if !Self::can_have_shortcut(&entry.id) {
            return;
        }
        let now = self.shortcuts.get(&entry.id).copied();
        let note = match now {
            Some(now) if Self::shortcut_refused(&entry.id) => {
                format!("Another app has {now}. Press other keys, or Esc.").into()
            }
            Some(_) | None => "Press Ctrl, Alt or Win with a key, or Esc.".into(),
        };
        let mut recording = Recording {
            now,
            note,
            asked: None,
            listening: false,
        };
        recording.listen();
        let given = Given::Shortcut(recording);
        self.assign(Assign { entry, given }, at, cx);
    }

    fn assign(&mut self, assign: Assign, at: usize, cx: &mut Context<Self>) {
        self.select(at, cx);
        self.panel = None;
        self.assign = Some(assign);
        cx.notify();
    }

    fn close_assign(&mut self, cx: &mut Context<Self>) {
        self.assign = None;
        cx.notify();
    }

    pub(super) fn remove_alias(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(entry) = self.entry(at).cloned() {
            self.save_alias(&entry, "", cx);
        }
    }

    pub(super) fn remove_shortcut(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(entry) = self.entry(at).cloned() {
            shortcuts::remove(&entry, cx);
            self.refilter(cx, true);
        }
    }

    fn save_alias(&mut self, entry: &Entry, alias: &str, cx: &mut Context<Self>) {
        let mut bindings = store::bindings();
        bindings.set_alias(&entry.id, &entry.name, alias);
        store::set_bindings(bindings);
        self.refilter(cx, true);
    }

    pub(super) fn on_assign_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let key = &event.keystroke;
        let held = key.modifiers;
        let Some(assign) = &mut self.assign else {
            return;
        };
        let alias = match &mut assign.given {
            Given::Alias(alias) => alias,
            Given::Shortcut(_) => {
                let mods = Mods {
                    ctrl: held.control,
                    alt: held.alt,
                    shift: held.shift,
                    win: held.platform,
                };
                if key.key == "escape" && mods == Mods::default() {
                    return self.close_assign(cx);
                }
                return match Hotkey::typed(mods, &key.key) {
                    Ok(hotkey) => self.press(hotkey, cx),
                    Err(refused) => self.refuse(refused, cx),
                };
            }
        };
        let command = held.control || held.alt || held.platform;
        let altgr = held.control && held.alt && !held.platform;
        match key.key.as_str() {
            "escape" => return self.close_assign(cx),
            "enter" => {
                let (entry, alias) = (assign.entry.clone(), std::mem::take(alias));
                self.close_assign(cx);
                return self.save_alias(&entry, &alias, cx);
            }
            "backspace" => {
                alias.pop();
            }
            "space" if !command => alias.push(' '),
            _ => match key.key_char.as_deref() {
                Some(typed) if (!command || altgr) && !typed.chars().any(char::is_control) => {
                    // No longer than what is kept of it.
                    if alias_of(&format!("{alias}{typed}")) != alias_of(alias) {
                        alias.push_str(typed);
                    }
                }
                _ => return,
            },
        }
        cx.notify();
    }

    fn on_heard(&mut self, heard: Heard, cx: &mut Context<Self>) {
        let Some(recording) = self.recording() else {
            return;
        };
        if heard.recorded.is_some() {
            recording.listening = false;
        }
        match (heard.recorded, heard.refused) {
            (Some(Recorded::Cancelled), _) => self.close_assign(cx),
            (Some(Recorded::Hotkey(hotkey)), _) => self.press(hotkey, cx),
            (None, Some(refused)) => self.refuse(refused, cx),
            (None, None) => {}
        }
    }

    fn recording(&mut self) -> Option<&mut Recording> {
        match &mut self.assign.as_mut()?.given {
            Given::Alias(_) => None,
            Given::Shortcut(recording) => Some(recording),
        }
    }

    /// `hotkey` was pressed for the entry: give it, or say who has it and listen on.
    fn press(&mut self, hotkey: Hotkey, cx: &mut Context<Self>) {
        let Some(Assign {
            entry,
            given: Given::Shortcut(recording),
        }) = &mut self.assign
        else {
            return;
        };
        let note = match shortcuts::holder(&entry.id, hotkey) {
            Some(Holder::Feature(has_it)) => format!("{has_it}. Press other keys, or Esc."),
            Some(Holder::Entry(name)) if recording.asked != Some(hotkey) => {
                recording.asked = Some(hotkey);
                format!("{name} has {hotkey}. Press it again to move it here.")
            }
            Some(Holder::Entry(_)) | None => {
                if shortcuts::give(entry, hotkey, cx) {
                    self.close_assign(cx);
                    return self.refilter(cx, true);
                }
                format!("Another app has {hotkey}. Press other keys, or Esc.")
            }
        };
        recording.note = note.into();
        recording.listen();
        cx.notify();
    }

    fn refuse(&mut self, refused: Refused, cx: &mut Context<Self>) {
        if let Some(recording) = self.recording() {
            recording.note = refused.message().into();
            cx.notify();
        }
    }

    pub(super) fn assign_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Assign { entry, given } = self.assign.as_ref()?;
        let (title, field, note) = match given {
            Given::Alias(alias) => {
                let field = match alias.is_empty() {
                    true => div().text_color(rgba(FAINT)).child("Type an alias"),
                    false => div().child(format!("{alias}\u{258f}")),
                };
                (
                    "Alias",
                    field.into_any_element(),
                    self.alias_note(entry, alias),
                )
            }
            Given::Shortcut(recording) => {
                let field = match recording.now {
                    Some(now) => keycaps(now).into_any_element(),
                    None => (div().text_color(rgba(FAINT)).child("Press the shortcut"))
                        .into_any_element(),
                };
                ("Shortcut", field, recording.note.clone())
            }
        };
        let note = div()
            .px(px(12.0))
            .pt(px(8.0))
            .pb(px(6.0))
            .w(px(LOOK.width - 14.0))
            .text_size(px(12.0))
            .font_weight(FontWeight::NORMAL)
            .text_color(rgba(MUTED))
            .child(note);
        let close =
            |this: &mut Palette, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Palette>| {
                this.close_assign(cx);
            };
        let title = format!("{title} for {}", entry.name).to_uppercase();
        let content = [action_panel::field(&LOOK, field), note.into_any_element()];
        let layer = action_panel::card(&LOOK, title.into(), content)
            .on_mouse_down(MouseButton::Left, cx.listener(close))
            .on_mouse_down(MouseButton::Right, cx.listener(close));
        Some(layer.into_any_element())
    }

    fn alias_note(&self, entry: &Entry, alias: &str) -> SharedString {
        let kept = alias_of(alias);
        if kept.is_empty() {
            return match self.bindings.alias(&entry.id) {
                Some(_) => "Enter removes it.".into(),
                None => format!("A few letters that find {} first.", entry.name).into(),
            };
        }
        match self.bindings.alias_holder(&entry.id, &kept) {
            Some(name) => format!("{name} has this alias. Enter moves it here.").into(),
            None => "Enter saves it.".into(),
        }
    }
}

/// A shortcut as its keys' caps.
pub(super) fn keycaps(hotkey: Hotkey) -> gpui::Div {
    let keys = hotkey.to_string();
    (div().flex().flex_none().gap(px(3.0)))
        .children(keys.split('+').map(|key| keycap(key.to_owned())))
}

/// An alias beside its entry's name.
pub(super) fn badge(alias: &str) -> gpui::Div {
    div()
        .flex_none()
        .h(px(20.0))
        .px(px(7.0))
        .flex()
        .items_center()
        .rounded(px(5.0))
        .border_1()
        .border_color(rgba(KEYCAP))
        .text_size(px(12.0))
        .text_color(rgba(MUTED))
        .child(alias.to_owned())
}
