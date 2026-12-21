//! The launcher's calculator: a query typed into the launcher's search, answered in place.
//! Arithmetic and units are fend's (`engine`); the phrasings people type into a launcher
//! ("15% tip on $80", "square root of 625", "145 mins to timespan") are turned into fend's
//! syntax or worked out here first. Dates and time zones are jiff's, from its bundled zone data.

mod color;
mod dates;
mod engine;
pub mod history;
mod lists;
mod money;
mod phrase;
pub mod rates;
mod spans;

use std::sync::Arc;

use fend_core::Context;
use jiff::Zoned;

use rates::Rates;

pub use phrase::{Currency, currency};

/// The launcher row id the calculator's answer stands under, for its actions panel.
pub const ID: &str = "breve:calculator";

/// What a query works out to.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// What Enter copies: `3.048 m`, `$92`.
    pub value: String,
    /// The value as shown, its thousands grouped: `1,024`.
    pub shown: String,
    pub approximate: bool,
    /// A second line under the answer: the tip in a total, the interest in a balance.
    pub detail: Option<String>,
    /// The colour a colour answer shows as a swatch, as RGBA bytes.
    pub color: Option<[u8; 4]>,
}

/// The parts of an answer worked out before the currency symbol goes back on.
#[derive(Clone, Debug, PartialEq)]
struct Worked {
    value: String,
    approximate: bool,
    detail: Option<String>,
}

impl Worked {
    fn of(value: engine::Value) -> Worked {
        Worked {
            value: value.text,
            approximate: value.approximate,
            detail: None,
        }
    }
}

/// How breve's own units are sized.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// The pixels in an inch: CSS's 96 unless a query says `at 72 ppi`.
    pub pixels_per_inch: f64,
    /// The pixels in a `rem` or an `em`.
    pub rem_pixels: f64,
    /// Times read `17:43` rather than `5:43 PM`.
    pub hour_24: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            pixels_per_inch: 96.0,
            rem_pixels: 16.0,
            hour_24: false,
        }
    }
}

/// The calculator, its units defined once.
pub struct Calculator {
    context: Context,
    options: Options,
    rates: Option<Arc<Rates>>,
    places: dates::Places,
}

impl Calculator {
    #[cfg(test)]
    pub fn new(options: Options) -> Calculator {
        Calculator::with_rates(options, None)
    }

    /// A calculator that converts currencies and crypto at `rates`.
    pub fn with_rates(options: Options, rates: Option<Arc<Rates>>) -> Calculator {
        let mut calculator = Calculator {
            context: Context::new(),
            options,
            rates,
            places: dates::Places::new(),
        };
        calculator.context = calculator.build(options.pixels_per_inch);
        calculator
    }

    fn build(&self, pixels_per_inch: f64) -> Context {
        let mut context = engine::context(pixels_per_inch, self.options.rem_pixels);
        if let Some(rates) = &self.rates {
            rates::attach(&mut context, rates);
        }
        context
    }

    /// The answer to `query` at the moment `now`, dates and time zones included.
    pub fn answer_at(&self, query: &str, now: &Zoned) -> Option<Answer> {
        let here = dates::Here {
            now,
            places: &self.places,
            hour_24: self.options.hour_24,
        };
        match dates::work(query, &here) {
            Some(worked) => Some(Answer {
                shown: worked.value.clone(),
                value: worked.value,
                approximate: false,
                detail: worked.detail,
                color: None,
            }),
            None => self.answer(query),
        }
    }

    /// The answer to `query`, or None where it isn't a calculation: no digits, nothing fend
    /// can read, or nothing more than the query already says (`5`, `3d`). Dates need
    /// [`Calculator::answer_at`].
    pub fn answer(&self, query: &str) -> Option<Answer> {
        let query = query.trim();
        if let Some((worked, color)) = color::work(query, &self.context) {
            return Some(Answer {
                shown: worked.value.clone(),
                value: worked.value,
                approximate: false,
                detail: worked.detail,
                color,
            });
        }
        if !query.chars().any(|character| character.is_ascii_digit()) {
            return None;
        }
        let rated = self
            .rates
            .as_deref()
            .filter(|rates| rates::mentions(query, Some(rates)));
        let (bare, currency) = match rated {
            Some(_) => (rates::spell(query), None),
            None => currency(query),
        };
        let (bare, context) = self.with_pixels(&bare);
        let context = context.as_ref().unwrap_or(&self.context);
        let worked = money::work(&bare, context)
            .or_else(|| spans::work(&bare, context))
            .or_else(|| lists::work(&bare, context))
            .or_else(|| engine::run(&phrase::rewrite(&bare), context).map(Worked::of))?;
        if same(&worked.value, query) || worked.value.is_empty() {
            return None;
        }
        let worked = match rated {
            Some(rates)
                if worked
                    .value
                    .split_once(' ')
                    .is_some_and(|(_, unit)| rates::is_currency(unit, rates)) =>
            {
                Worked {
                    value: rates::to_cents(&worked.value).unwrap_or(worked.value),
                    approximate: false,
                    detail: Some(format!("Rates from {}", rates.date)),
                }
            }
            Some(_) | None => worked,
        };
        let grouped = !phrase::asks_for_base(query);
        let worked = Worked {
            value: scientific(&worked.value).unwrap_or(worked.value),
            ..worked
        };
        let value = currency.map_or(worked.value.clone(), |currency| currency.put(&worked.value));
        let shown = if grouped {
            group(&value)
        } else {
            value.clone()
        };
        let detail = worked
            .detail
            .map(|detail| currency.map_or(detail.clone(), |currency| currency.put_all(&detail)))
            .map(|detail| if grouped { group(&detail) } else { detail });
        Some(Answer {
            value,
            shown,
            approximate: worked.approximate,
            detail,
            color: None,
        })
    }

    /// The query that converts `answer` back to the unit `query` started in: `10ft in m`
    /// swaps to `3.048 m in ft`. None where the query isn't a conversion.
    pub fn swapped(&self, query: &str, answer: &Answer) -> Option<String> {
        let (from, _) = phrase::split_conversion(query.trim())?;
        let (bare, _) = currency(from);
        let source = engine::run(&phrase::rewrite(&bare), &self.context)?;
        if source.unit.is_empty() {
            return None;
        }
        Some(format!("{} in {}", answer.value, source.unit))
    }

    /// A query ending `at 72 ppi` or `at 300 dpi` sizes `px` for itself.
    fn with_pixels(&self, query: &str) -> (String, Option<Context>) {
        let lower = query.to_ascii_lowercase();
        let Some(at) = lower.rfind(" at ") else {
            return (query.to_string(), None);
        };
        let tail = lower[at + 4..].trim();
        let number = tail
            .strip_suffix("ppi")
            .or_else(|| tail.strip_suffix("dpi"))
            .and_then(|number| number.trim().parse::<f64>().ok())
            .filter(|number| *number > 0.0);
        match number {
            Some(pixels_per_inch) => (query[..at].to_string(), Some(self.build(pixels_per_inch))),
            None => (query.to_string(), None),
        }
    }
}

/// Whether an answer only repeats its query, spacing, grouping and case aside.
fn same(value: &str, query: &str) -> bool {
    let squeeze = |text: &str| {
        text.chars()
            .filter(|character| !character.is_whitespace() && *character != ',')
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    squeeze(value) == squeeze(query)
}

/// A whole number too long to read, in scientific notation: `1e100`, `1.2676506e30`.
fn scientific(value: &str) -> Option<String> {
    let (sign, digits) = value
        .strip_prefix('-')
        .map_or(("", value), |digits| ("-", digits));
    if digits.len() <= 21 || !digits.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    let significant = digits[..10].trim_end_matches('0');
    let mantissa = match significant.len() {
        0 | 1 => digits[..1].to_string(),
        _ => format!("{}.{}", &significant[..1], &significant[1..]),
    };
    Some(format!("{sign}{mantissa}e{}", digits.len() - 1))
}

/// `text` with the integer part of each decimal number of four or more digits grouped by
/// thousands: `1234567.5 m` reads `1,234,567.5 m`.
pub fn group(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut grouped = String::with_capacity(text.len() + text.len() / 3);
    let mut at = 0;
    while at < characters.len() {
        if !characters[at].is_ascii_digit() {
            grouped.push(characters[at]);
            at += 1;
            continue;
        }
        let end = (at..characters.len())
            .find(|&index| !characters[index].is_ascii_digit())
            .unwrap_or(characters.len());
        let digits = &characters[at..end];
        let fraction =
            at > 0 && (characters[at - 1] == '.' || characters[at - 1].is_alphanumeric());
        let date = characters
            .get(end)
            .is_some_and(|next| matches!(next, '-' | ':' | '/'));
        for (index, digit) in digits.iter().enumerate() {
            if !fraction
                && !date
                && digits.len() >= 4
                && index > 0
                && (digits.len() - index).is_multiple_of(3)
            {
                grouped.push(',');
            }
            grouped.push(*digit);
        }
        at = end;
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(query: &str) -> Option<String> {
        Calculator::new(Options::default())
            .answer(query)
            .map(|answer| answer.shown)
    }

    #[test]
    fn arithmetic_and_conversions_answer() {
        assert_eq!(shown("5 + 3 * 2").as_deref(), Some("11"));
        assert_eq!(shown("10ft in m").as_deref(), Some("3.048 m"));
        assert_eq!(shown("2 power 10").as_deref(), Some("1,024"));
        assert_eq!(shown("square root of 625").as_deref(), Some("25"));
        assert_eq!(shown("10K").as_deref(), Some("10,000"));
    }

    #[test]
    fn what_is_no_calculation_has_no_answer() {
        for query in [
            "Firefox",
            "5",
            "3d",
            "Visual Studio 2022",
            "7-Zip",
            "10 ft",
            "",
        ] {
            assert_eq!(shown(query), None, "{query}");
        }
    }

    #[test]
    fn a_currency_symbol_carries_through() {
        let answer = Calculator::new(Options::default()).answer("$1200 * 3");
        assert_eq!(answer.map(|answer| answer.shown).as_deref(), Some("$3,600"));
    }

    #[test]
    fn pixels_follow_the_density_asked_for() {
        assert_eq!(shown("2 inches in px at 72 ppi").as_deref(), Some("144 px"));
        assert_eq!(shown("2 inches in px").as_deref(), Some("192 px"));
    }

    #[test]
    fn a_conversion_swaps_back() {
        let calculator = Calculator::new(Options::default());
        let answer = calculator.answer("10ft in m");
        let swapped = answer.and_then(|answer| calculator.swapped("10ft in m", &answer));
        assert_eq!(swapped.as_deref(), Some("3.048 m in ft"));
        let answer = calculator.answer("2 + 2");
        assert_eq!(
            answer.and_then(|answer| calculator.swapped("2 + 2", &answer)),
            None
        );
    }

    #[test]
    fn grouping_leaves_decimals_bases_and_words_alone() {
        assert_eq!(group("1234567.12345 m"), "1,234,567.12345 m");
        assert_eq!(group("999"), "999");
        assert_eq!(group("0.0000001"), "0.0000001");
        assert_eq!(group("-1234"), "-1,234");
        assert_eq!(group("1 3/4"), "1 3/4");
        assert_eq!(group("Rates from 2026-12-15"), "Rates from 2026-12-15");
    }

    #[test]
    fn dates_answer_at_a_moment_and_maths_still_does() {
        let calculator = Calculator::new(Options {
            hour_24: true,
            ..Options::default()
        });
        let zone = jiff::tz::TimeZoneDatabase::bundled()
            .get("Europe/Paris")
            .unwrap();
        let now = jiff::civil::date(2026, 12, 16)
            .at(9, 5, 0, 0)
            .to_zoned(zone)
            .unwrap();
        let shown = |query: &str| calculator.answer_at(query, &now).map(|answer| answer.shown);
        assert_eq!(shown("time in tokyo").as_deref(), Some("17:05"));
        assert_eq!(
            shown("week 1 2027").as_deref(),
            Some("Mon 4 Jan 2027 \u{2013} Sun 10 Jan 2027")
        );
        assert_eq!(shown("2 + 2").as_deref(), Some("4"));
        assert_eq!(calculator.answer("time in tokyo"), None);
    }

    #[test]
    fn long_whole_numbers_go_scientific() {
        assert_eq!(shown("10^100").as_deref(), Some("1e100"));
        assert_eq!(shown("2^100").as_deref(), Some("1.2676506e30"));
        assert_eq!(shown("2^64").as_deref(), Some("18,446,744,073,709,551,616"));
    }
}
