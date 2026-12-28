//! The calculator in the launcher's search: a query that works out (`10ft in m`, `15% tip on $80`,
//! `time in tokyo`, `#ff6363`) gets an answer card above the results, selected first. Enter copies
//! the answer, Ctrl+Enter puts it in the search, Ctrl+Shift+Enter swaps a conversion's units. The
//! rules are `model::calc`; this is the card, the keys and the exchange rates, which are fetched
//! on a worker thread only when a query names a currency and the saved ones are older than
//! `rates::STALE_SECONDS`.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, ClipboardItem, ClipboardKind, Context, FontWeight, MouseButton, MouseMoveEvent,
    MouseUpEvent, SharedString, div, prelude::*, px, rgba,
};

use super::palette::Palette;
use super::view::{MUTED, ROW};
use super::{cache, store};
use crate::clipboard::view::{DIM, TEXT};
use crate::log::LogErr;
use crate::os::http::{self, Response};
use crate::sheen;
use model::calc::rates::{self, Rates};
use model::calc::{Answer, Calculator, Options};
use model::launcher::actions::Action;
use model::launcher::list::{Row, Section};
#[cfg(windows)]
use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_STIMEFORMAT};
#[cfg(windows)]
use windows::core::PCWSTR;

/// The answer card's height in the list.
pub(super) const CARD: f32 = 96.0;
/// Each half of the card; text in it wraps at a set width, since GPUI measures unwrapped text
/// before the row is laid out.
const HALF: f32 = 300.0;
const RATES_FILE: &str = "rates.json";
/// The free currency API's daily file of a dollar's worth of each currency, and its mirror.
const RATE_SOURCES: [(&str, &str); 2] = [
    (
        "cdn.jsdelivr.net",
        "/npm/@fawazahmed0/currency-api@latest/v1/currencies/usd.json",
    ),
    ("latest.currency-api.pages.dev", "/v1/currencies/usd.json"),
];
const RATES_LIMIT: usize = 1 << 20;

/// The calculator, its answer to the query, and the rates it converts at.
pub(super) struct Calc {
    calculator: Calculator,
    pub(super) answer: Option<Answer>,
    rates: Option<(Arc<Rates>, u64)>,
    fetching: bool,
}

impl Calc {
    pub(super) fn new() -> Calc {
        let rates = saved_rates();
        Calc {
            calculator: Calculator::with_rates(
                options(),
                rates.as_ref().map(|(rates, _)| rates.clone()),
            ),
            answer: None,
            rates,
            fetching: false,
        }
    }

    /// Work out `query`; whether rates should be fetched for it.
    fn update(&mut self, query: &str) -> bool {
        self.answer = match query.trim().is_empty() {
            true => None,
            false => self.calculator.answer_at(query, &jiff::Zoned::now()),
        };
        let rates = self.rates.as_ref().map(|(rates, _)| rates.as_ref());
        let stale = self
            .rates
            .as_ref()
            .is_none_or(|(_, fetched)| rates::stale(*fetched, seconds_now()));
        !self.fetching && stale && rates::mentions(query, rates)
    }
}

fn options() -> Options {
    Options {
        hour_24: hour_24(),
        ..Options::default()
    }
}

fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// The rates saved by the last fetch, and when it was.
fn saved_rates() -> Option<(Arc<Rates>, u64)> {
    let file = cache::folder()?.join(RATES_FILE);
    let bytes = std::fs::read(&file).ok()?;
    let fetched = std::fs::metadata(&file)
        .and_then(|metadata| metadata.modified())
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((Arc::new(Rates::parse(&bytes)?), fetched))
}

/// Fetch today's rates and save them, from whichever source answers. Blocks.
fn fetch_rates() -> Option<Rates> {
    for (host, path) in RATE_SOURCES {
        let Response::Body(body) = http::get(host, path, RATES_LIMIT) else {
            continue;
        };
        let Some(rates) = Rates::parse(&body) else {
            continue;
        };
        if let Some(folder) = cache::folder() {
            std::fs::create_dir_all(&folder)
                .and_then(|()| std::fs::write(folder.join(RATES_FILE), &body))
                .log_err();
        }
        return Some(rates);
    }
    eprintln!("breve: could not fetch exchange rates");
    None
}

/// Whether the user's clock reads 17:00 rather than 5 PM.
#[cfg(windows)]
pub(super) fn hour_24() -> bool {
    let mut format = [0u16; 80];
    let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_STIMEFORMAT, Some(&mut format)) };
    let length = usize::try_from(length).unwrap_or(0).min(format.len());
    String::from_utf16_lossy(&format[..length]).contains('H')
}

/// Whether the user's clock reads 17:00 rather than 5 PM: from the locale, as glibc's own
/// `%X` would say for the common ones.
#[cfg(not(windows))]
pub(super) fn hour_24() -> bool {
    let locale = ["LC_ALL", "LC_TIME", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default();
    let twelve = [
        "en_US", "en_CA", "en_AU", "en_NZ", "en_IN", "en_PH", "es_US", "hi_IN", "ar_",
    ];
    !twelve.iter().any(|prefix| locale.starts_with(prefix))
}

impl Palette {
    /// Work out the query and put its answer first in `rows`; fetch rates if it needs them.
    pub(super) fn calculate(&mut self, cx: &mut Context<Self>) {
        if self.calc.update(&self.query) {
            self.calc.fetching = true;
            let (sender, receiver) = async_channel::bounded(1);
            std::thread::spawn(move || sender.send_blocking(fetch_rates()).log_err());
            cx.spawn(async move |this, cx| {
                let Ok(rates) = receiver.recv().await else {
                    return;
                };
                this.update(cx, |this, cx| {
                    this.calc.fetching = false;
                    if let Some(rates) = rates {
                        let rates = Arc::new(rates);
                        this.calc.calculator =
                            Calculator::with_rates(options(), Some(rates.clone()));
                        this.calc.rates = Some((rates, seconds_now()));
                        this.refilter(cx, true);
                    }
                })
                .log_err();
            })
            .detach();
        }
        // An alias the user gave is what they mean by it, even one that works out.
        if self.bindings.is_alias(&self.query) {
            self.calc.answer = None;
        }
        if self.calc.answer.is_some() {
            self.rows.insert(
                0,
                Row {
                    section: Section::Calculator,
                    index: usize::MAX,
                },
            );
        }
    }

    pub(super) fn is_answer(&self, at: usize) -> bool {
        self.finder().is_none()
            && (self.rows.get(at)).is_some_and(|row| row.section == Section::Calculator)
    }

    /// A row's height: the answer card's, or a list row's.
    pub(super) fn row_height(&self, at: usize) -> f32 {
        if self.is_answer(at) { CARD } else { ROW }
    }

    /// Whether the answer is a conversion that turns around.
    pub(super) fn swappable(&self) -> bool {
        self.calc
            .answer
            .as_ref()
            .and_then(|answer| self.calc.calculator.swapped(&self.query, answer))
            .is_some()
    }

    /// Enter on the answer card: copy it; with Ctrl, put it in the search; with Ctrl+Shift, swap.
    pub(super) fn answer_key(&mut self, ctrl: bool, shift: bool, cx: &mut Context<Self>) {
        let action = match (ctrl, shift) {
            (true, true) => Action::SwapUnits,
            (true, false) => Action::PutAnswerInSearch,
            (false, _) => Action::CopyAnswer,
        };
        self.run_answer(action, cx);
    }

    /// One of the calculator's actions. Others do nothing here.
    pub(super) fn run_answer(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(answer) = self.calc.answer.clone() else {
            return;
        };
        match action {
            Action::CopyAnswer => {
                store::record_calculation(&self.query, &answer.value, seconds_now());
                cx.write_clipboard(
                    ClipboardKind::Standard,
                    ClipboardItem::new_string(answer.value),
                );
                self.fold(cx, true);
            }
            Action::CopyQuestion => {
                cx.write_clipboard(
                    ClipboardKind::Standard,
                    ClipboardItem::new_string(self.query.clone()),
                );
                self.fold(cx, true);
            }
            Action::PutAnswerInSearch => {
                store::record_calculation(&self.query, &answer.value, seconds_now());
                self.search_for(answer.value, cx);
            }
            Action::ShowHistory => self.show_history(cx),
            Action::SwapUnits => {
                if let Some(swapped) = self.calc.calculator.swapped(&self.query, &answer) {
                    self.search_for(swapped, cx);
                }
            }
            Action::OpenApplication
            | Action::RunCommand
            | Action::OpenPage
            | Action::Quick(_)
            | Action::RunAsAdministrator
            | Action::OpenFileLocation
            | Action::OpenFile
            | Action::PreviewFile
            | Action::LeaveFolderOut
            | Action::CopyFile
            | Action::AddFavorite
            | Action::RemoveFavorite
            | Action::MoveUpFavorite
            | Action::MoveDownFavorite
            | Action::SetAlias
            | Action::RemoveAlias
            | Action::SetShortcut
            | Action::RemoveShortcut
            | Action::CopyPath => {}
        }
    }

    fn search_for(&mut self, query: String, cx: &mut Context<Self>) {
        self.query = query;
        self.selected = 0;
        self.refilter(cx, false);
    }

    /// The answer card: the question on the left, the answer on the right with its detail
    /// under it, and a swatch for a colour.
    pub(super) fn answer_card(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(answer) = &self.calc.answer else {
            return div().into_any_element();
        };
        let question = div()
            .w(px(HALF))
            .flex_none()
            .text_center()
            .text_size(px(18.0))
            .text_color(rgba(DIM))
            .line_clamp(2)
            .text_ellipsis()
            .child(SharedString::from(self.query.trim().to_string()));
        let swatch = answer.color.map(|[red, green, blue, alpha]| {
            let color = u32::from_be_bytes([red, green, blue, alpha]);
            div()
                .size(px(22.0))
                .flex_none()
                .rounded(px(6.0))
                .border_1()
                .border_color(rgba(0xffffff33))
                .bg(rgba(color))
        });
        let caption = match (&answer.detail, answer.approximate) {
            (Some(detail), true) => Some(format!("\u{2248} {detail}")),
            (Some(detail), false) => Some(detail.clone()),
            (None, true) => Some("Approximately".to_string()),
            (None, false) => None,
        };
        let result = div()
            .w(px(HALF))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .children(swatch)
                    .child(
                        div()
                            .when(answer.color.is_none(), |text| {
                                text.w(px(HALF)).text_center()
                            })
                            .line_clamp(1)
                            .text_ellipsis()
                            .text_size(px(24.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgba(TEXT))
                            .child(SharedString::from(answer.shown.clone())),
                    ),
            )
            .children(caption.map(|caption| {
                div()
                    .w(px(HALF))
                    .text_center()
                    .line_clamp(1)
                    .text_ellipsis()
                    .text_size(px(12.0))
                    .text_color(rgba(MUTED))
                    .child(SharedString::from(caption))
            }));
        div()
            .id(("answer", at))
            .size_full()
            .flex()
            .items_center()
            .justify_between()
            .px(px(12.0))
            .rounded(px(sheen::ROW_RADIUS))
            .child(question)
            .child(
                div()
                    .flex_none()
                    .text_size(px(18.0))
                    .text_color(rgba(MUTED))
                    .child("\u{2192}"),
            )
            .child(result)
            .on_mouse_move(
                cx.listener(move |this, _: &MouseMoveEvent, _, cx| this.hover_row(at, cx)),
            )
            .on_click(cx.listener(|this, _, _, cx| this.run_answer(Action::CopyAnswer, cx)))
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseUpEvent, _, cx| this.open_panel(at, cx)),
            )
            .into_any_element()
    }
}
