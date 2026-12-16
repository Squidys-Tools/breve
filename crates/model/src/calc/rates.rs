//! Currencies and crypto: exchange rates read from the free currency API's daily file (a
//! dollar's worth of every currency it lists), handed to fend, and the names and symbols people
//! type for them. Rates are fetched by the app only when a query names a currency; nothing here
//! polls.

use std::collections::BTreeMap;
use std::sync::Arc;

use fend_core::{Context, CustomUnitAttribute, ExchangeRateFnV2, ExchangeRateFnV2Options};
use serde::Deserialize;

use super::phrase::contains_phrase;

/// How long a day's rates are used before a query that needs them asks for new ones.
pub const STALE_SECONDS: u64 = 6 * 60 * 60;

/// A dollar's worth of each currency, by upper-case code, and the day they are from.
#[derive(Clone, Debug, PartialEq)]
pub struct Rates {
    per_dollar: BTreeMap<String, f64>,
    pub date: String,
}

#[derive(Deserialize)]
struct Daily {
    date: String,
    usd: BTreeMap<String, f64>,
}

impl Rates {
    /// The currency API's `usd.json`: `{"date": "2026-12-15", "usd": {"eur": 0.95, ...}}`.
    pub fn parse(json: &[u8]) -> Option<Rates> {
        let daily: Daily = serde_json::from_slice(json).ok()?;
        let per_dollar: BTreeMap<String, f64> = daily
            .usd
            .into_iter()
            .filter(|(_, rate)| rate.is_finite() && *rate > 0.0)
            .map(|(code, rate)| (code.to_ascii_uppercase(), rate))
            .collect();
        (!per_dollar.is_empty()).then_some(Rates {
            per_dollar,
            date: daily.date,
        })
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn of(date: &str, rates: &[(&str, f64)]) -> Rates {
        Rates {
            per_dollar: rates
                .iter()
                .map(|(code, rate)| ((*code).to_string(), *rate))
                .collect(),
            date: date.to_string(),
        }
    }

    fn has(&self, code: &str) -> bool {
        self.per_dollar.contains_key(&code.to_ascii_uppercase())
    }
}

/// Whether rates fetched at `fetched` (seconds since 1970) should be fetched again at `now`.
pub fn stale(fetched: u64, now: u64) -> bool {
    now.saturating_sub(fetched) >= STALE_SECONDS
}

struct Handler(Arc<Rates>);

impl ExchangeRateFnV2 for Handler {
    fn relative_to_base_currency(
        &self,
        currency: &str,
        _: &ExchangeRateFnV2Options,
    ) -> Result<f64, Box<dyn std::error::Error + Send + Sync + 'static>> {
        self.0
            .per_dollar
            .get(currency)
            .copied()
            .ok_or_else(|| format!("no rate for {currency}").into())
    }
}

/// Crypto, which fend has no code for: the code, and the name people type.
const CRYPTO: &[(&str, &str, &str)] = &[
    ("BTC", "bitcoin", "bitcoins"),
    ("ETH", "ether", "ethers"),
    ("ETH", "ethereum", "ethereum"),
    ("SOL", "solana", "solana"),
    ("XRP", "ripple", "ripple"),
    ("DOGE", "dogecoin", "dogecoins"),
    ("ADA", "cardano", "cardano"),
    ("LTC", "litecoin", "litecoins"),
    ("DOT", "polkadot", "polkadot"),
    ("XMR", "monero", "monero"),
    ("USDT", "tether", "tether"),
    ("USDC", "usdc", "usdc"),
    ("BNB", "bnb", "bnb"),
    ("TRX", "tron", "tron"),
    ("AVAX", "avalanche", "avalanche"),
];

/// Currency names fend doesn't know, as Raycast reads them.
const NAMES: &[(&str, &str, &str)] = &[
    ("yen", "yen", "JPY"),
    ("won", "won", "KRW"),
    ("rupiah", "rupiah", "IDR"),
    ("rupee", "rupees", "INR"),
    ("yuan", "yuan", "CNY"),
    ("renminbi", "renminbi", "CNY"),
    ("rmb", "rmb", "CNY"),
    ("franc", "francs", "CHF"),
    ("baht", "baht", "THB"),
    ("ruble", "rubles", "RUB"),
    ("rouble", "roubles", "RUB"),
    ("lira", "liras", "TRY"),
    ("shekel", "shekels", "ILS"),
    ("dong", "dong", "VND"),
    ("ringgit", "ringgit", "MYR"),
    ("naira", "naira", "NGN"),
    ("hryvnia", "hryvnias", "UAH"),
    ("zloty", "zlotys", "PLN"),
    ("rand", "rand", "ZAR"),
    ("reais", "reais", "BRL"),
    ("peso", "pesos", "MXN"),
    ("pence", "pence", "0.01 GBP"),
    ("penny", "pennies", "0.01 GBP"),
    ("eurocent", "eurocents", "0.01 EUR"),
];

/// Symbols fend can't read before a number, by code.
const SYMBOLS: &[(char, &str)] = &[
    ('$', "USD"),
    ('€', "EUR"),
    ('£', "GBP"),
    ('¥', "JPY"),
    ('₹', "INR"),
    ('₩', "KRW"),
    ('₽', "RUB"),
    ('₺', "TRY"),
    ('₪', "ILS"),
    ('₫', "VND"),
    ('฿', "THB"),
    ('₱', "PHP"),
    ('₴', "UAH"),
    ('₦', "NGN"),
    ('₡', "CRC"),
    ('₲', "PYG"),
    ('₵', "GHS"),
    ('₸', "KZT"),
];

/// Common codes, for telling a currency query before any rates are at hand.
const COMMON: &[&str] = &[
    "USD", "EUR", "GBP", "JPY", "CNY", "INR", "CAD", "AUD", "NZD", "CHF", "SEK", "NOK", "DKK",
    "PLN", "CZK", "HUF", "RON", "BGN", "TRY", "RUB", "UAH", "ILS", "AED", "SAR", "ZAR", "NGN",
    "EGP", "KES", "BRL", "MXN", "ARS", "CLP", "COP", "PEN", "KRW", "HKD", "SGD", "TWD", "THB",
    "VND", "IDR", "MYR", "PHP", "PKR", "BDT", "ISK", "BTC", "ETH",
];

/// A fend context with `rates` behind its currencies and crypto, and the names it lacks.
pub(super) fn attach(context: &mut Context, rates: &Arc<Rates>) {
    context.set_exchange_rate_handler_v2(Handler(Arc::clone(rates)));
    for (code, singular, plural) in CRYPTO {
        let Some(per_dollar) = rates.per_dollar.get(*code) else {
            continue;
        };
        let definition = format!("{} USD", 1.0 / per_dollar);
        context.define_custom_unit_v1(code, code, &definition, &CustomUnitAttribute::None);
        context.define_custom_unit_v1(singular, plural, code, &CustomUnitAttribute::None);
    }
    for (singular, plural, definition) in NAMES {
        context.define_custom_unit_v1(singular, plural, definition, &CustomUnitAttribute::None);
    }
    context.define_custom_unit_v1(
        "euro cent",
        "euro cents",
        "0.01 EUR",
        &CustomUnitAttribute::None,
    );
}

/// Whether `query` names a currency by code or name, or mixes currency symbols: a query that
/// needs rates. A lone symbol, as in `15% tip on $80`, doesn't.
pub fn mentions(query: &str, rates: Option<&Rates>) -> bool {
    let named = query
        .split(|character: char| !character.is_ascii_alphabetic())
        .filter(|letters| letters.len() >= 3)
        .any(|letters| {
            let code = letters.to_ascii_uppercase();
            COMMON.contains(&code.as_str())
                || (letters == code && rates.is_some_and(|rates| rates.has(&code)))
        });
    let names = CRYPTO
        .iter()
        .flat_map(|(_, singular, plural)| [*singular, *plural])
        .chain(
            NAMES
                .iter()
                .flat_map(|(singular, plural, _)| [*singular, *plural]),
        )
        .chain(["dollar", "dollars", "euro", "euros", "cent", "cents"]);
    let mut symbols = query
        .chars()
        .filter(|character| SYMBOLS.iter().any(|(symbol, _)| symbol == character));
    let first = symbols.next();
    let mixed = symbols.any(|symbol| Some(symbol) != first);
    named || mixed || names.into_iter().any(|name| contains_phrase(query, name))
}

/// `query` with currency symbols as codes fend reads (`€5` as `5 EUR`) and a code before an
/// amount moved after it (`USD1K` as `1K USD`).
pub(super) fn spell(query: &str) -> String {
    let characters: Vec<char> = query.chars().collect();
    let mut out = String::with_capacity(query.len() + 8);
    let mut at = 0;
    while at < characters.len() {
        let character = characters[at];
        if let Some((_, code)) = SYMBOLS.iter().find(|(symbol, _)| *symbol == character) {
            let end = (at + 1..characters.len())
                .find(|&index| !amount_character(characters[index]))
                .unwrap_or(characters.len());
            if end > at + 1 {
                let amount: String = characters[at + 1..end].iter().collect();
                out.push_str(&format!("{amount} {code}"));
                at = end;
            } else {
                out.push_str(&format!(" {code}"));
                at += 1;
            }
            continue;
        }
        out.push(character);
        at += 1;
    }
    code_first(&out)
}

fn amount_character(character: char) -> bool {
    character.is_ascii_digit() || matches!(character, '.' | ',' | 'k' | 'K' | 'M')
}

/// `USD1K` as `1K USD`.
fn code_first(text: &str) -> String {
    let mut words = Vec::new();
    for word in text.split(' ') {
        let letters: String = word.chars().take_while(char::is_ascii_uppercase).collect();
        let rest = &word[letters.len()..];
        if letters.len() == 3 && rest.starts_with(|character: char| character.is_ascii_digit()) {
            words.push(format!("{rest} {letters}"));
        } else {
            words.push(word.to_string());
        }
    }
    words.join(" ")
}

/// A currency amount to the cent, or to eight places under one: `0.00001234 BTC`.
pub(super) fn to_cents(value: &str) -> Option<String> {
    let (number, unit) = value.split_once(' ')?;
    let number: f64 = number.parse().ok()?;
    let places = if number.abs() >= 1.0 { 2 } else { 8 };
    let text = format!("{number:.places$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    Some(format!("{text} {unit}"))
}

/// Whether a result's unit is a currency: its answer reads to the cent.
pub(super) fn is_currency(unit: &str, rates: &Rates) -> bool {
    let unit = unit.trim();
    rates.has(unit)
        || CRYPTO
            .iter()
            .any(|(_, singular, plural)| unit == *singular || unit == *plural)
        || NAMES
            .iter()
            .any(|(singular, plural, _)| unit == *singular || unit == *plural)
        || ["dollars", "dollar", "euros", "euro", "$", "€", "£", "¥"].contains(&unit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calc::{Calculator, Options};

    fn calculator() -> Calculator {
        let rates = Rates::of(
            "2026-12-15",
            &[
                ("USD", 1.0),
                ("EUR", 0.9),
                ("GBP", 0.8),
                ("JPY", 150.0),
                ("KRW", 1400.0),
                ("BTC", 0.00001),
            ],
        );
        Calculator::with_rates(Options::default(), Some(Arc::new(rates)))
    }

    fn answer(query: &str) -> Option<(String, Option<String>)> {
        calculator()
            .answer(query)
            .map(|answer| (answer.shown, answer.detail))
    }

    fn shown(query: &str) -> Option<String> {
        answer(query).map(|(shown, _)| shown)
    }

    #[test]
    fn the_daily_file_parses() {
        let rates =
            Rates::parse(br#"{"date":"2026-12-15","usd":{"eur":0.9,"btc":0.00001,"bad":0}}"#);
        assert_eq!(
            rates,
            Some(Rates::of("2026-12-15", &[("EUR", 0.9), ("BTC", 0.00001)]))
        );
        assert_eq!(Rates::parse(b"not json"), None);
    }

    #[test]
    fn currencies_convert() {
        assert_eq!(
            answer("100 usd in gbp"),
            Some(("80 GBP".into(), Some("Rates from 2026-12-15".into())))
        );
        assert_eq!(shown("$100 in EUR").as_deref(), Some("90 EUR"));
        assert_eq!(shown("€5 + $5 in USD").as_deref(), Some("10.56 USD"));
        assert_eq!(shown("10 EUR to USD").as_deref(), Some("11.11 USD"));
        assert_eq!(shown("1000 USD to yen").as_deref(), Some("150,000 yen"));
        assert_eq!(shown("10000 won in usd").as_deref(), Some("7.14 USD"));
        assert_eq!(shown("USD1K in EUR").as_deref(), Some("900 EUR"));
    }

    #[test]
    fn crypto_converts() {
        assert_eq!(shown("1 BTC in EUR").as_deref(), Some("90,000 EUR"));
        assert_eq!(shown("0.5 bitcoin to usd").as_deref(), Some("50,000 USD"));
    }

    #[test]
    fn a_lone_symbol_stays_plain_maths() {
        assert_eq!(shown("15% tip on $80").as_deref(), Some("$92"));
        assert_eq!(shown("$1200 * 3").as_deref(), Some("$3,600"));
    }

    #[test]
    fn a_currency_query_is_told_apart() {
        assert!(mentions("100 usd in gbp", None));
        assert!(mentions("5 bitcoin", None));
        assert!(mentions("€5 + $5", None));
        assert!(mentions("USD1K", None));
        assert!(!mentions("$80 * 3", None));
        assert!(!mentions("10 ft in m", None));
        assert!(!mentions("Firefox", None));
        assert!(mentions("100 SEK in NOK", None));
    }

    #[test]
    fn rates_go_stale_after_six_hours() {
        assert!(!stale(1_000, 1_000 + STALE_SECONDS - 1));
        assert!(stale(1_000, 1_000 + STALE_SECONDS));
    }
}
