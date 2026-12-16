//! fend, the arithmetic and units underneath the calculator, set up once with the units it lacks
//! and run under a step budget so a runaway expression gives up instead of hanging the launcher.

use std::sync::atomic::{AtomicU32, Ordering};

use fend_core::{Context, CustomUnitAttribute, Interrupt, SpanKind, evaluate_with_interrupt};

/// fend checks for an interrupt many times a calculation; this many checks is far more than
/// any typed expression needs, and a fraction of a second at worst.
const BUDGET: u32 = 50_000;

/// One of fend's results, with its "approx." taken off.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Value {
    pub(super) text: String,
    pub(super) approximate: bool,
    /// The unit part of the result, without its number: `ft` for `10 ft`.
    pub(super) unit: String,
}

struct Steps(AtomicU32);

impl Interrupt for Steps {
    fn should_interrupt(&self) -> bool {
        self.0.fetch_add(1, Ordering::Relaxed) > BUDGET
    }
}

/// Units fend has no name for, by the names Raycast takes; names of several words are joined
/// by `phrase` first.
const UNITS: &[(&str, &str, &str)] = &[
    ("gpm", "gpm", "gallon / minute"),
    ("lpm", "lpm", "liter / minute"),
    ("legalcup", "legalcups", "240 ml"),
    ("cfm", "cfm", "foot^3 / minute"),
    ("knot", "knots", "1852 m / hour"),
];

/// A fend context with breve's extra units; `pixels_per_inch` sets `px`, `rem_pixels` sets
/// `rem` and `em`.
pub(super) fn context(pixels_per_inch: f64, rem_pixels: f64) -> Context {
    let mut context = Context::new();
    for (singular, plural, definition) in UNITS {
        context.define_custom_unit_v1(singular, plural, definition, &CustomUnitAttribute::None);
    }
    let pixel = format!("inch / {pixels_per_inch}");
    context.define_custom_unit_v1("px", "px", &pixel, &CustomUnitAttribute::None);
    context.define_custom_unit_v1("pixel", "pixels", &pixel, &CustomUnitAttribute::None);
    let rem = format!("{rem_pixels} px");
    context.define_custom_unit_v1("rem", "rem", &rem, &CustomUnitAttribute::None);
    context.define_custom_unit_v1("em", "em", &rem, &CustomUnitAttribute::None);
    context
}

/// Evaluate `input` with fend: None where it doesn't parse or has no value to show.
pub(super) fn run(input: &str, context: &Context) -> Option<Value> {
    let mut context = context.clone();
    let steps = Steps(AtomicU32::new(0));
    let result = evaluate_with_interrupt(input, &mut context, &steps).ok()?;
    if result.output_is_empty() {
        return None;
    }
    let mut unit = String::new();
    for span in result.get_main_result_spans() {
        if span.kind() != SpanKind::Number {
            unit.push_str(span.string());
        }
    }
    let text = result.get_main_result();
    let (text, approximate) = match text.strip_prefix("approx. ") {
        Some(rest) => (rest, true),
        None => (text, false),
    };
    let unit = unit.trim().trim_start_matches("approx.").trim().to_string();
    Some(Value {
        text: text.to_string(),
        approximate,
        unit,
    })
}

/// A number of `value`'s, when it is one with no unit.
pub(super) fn number(value: &Value) -> Option<f64> {
    if !value.unit.is_empty() {
        return None;
    }
    value.text.replace(',', "").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(input: &str) -> Option<String> {
        run(input, &context(96.0, 16.0)).map(|value| value.text)
    }

    #[test]
    fn fend_does_the_arithmetic_and_units() {
        assert_eq!(eval("5 + 3 * 2").as_deref(), Some("11"));
        assert_eq!(eval("10ft in m").as_deref(), Some("3.048 m"));
        assert_eq!(eval("1.75 to fraction").as_deref(), Some("7/4"));
    }

    #[test]
    fn breves_own_units_convert() {
        assert_eq!(eval("2rem in px").as_deref(), Some("32 px"));
        assert_eq!(eval("1 legalcup in ml").as_deref(), Some("240 ml"));
        assert_eq!(eval("96 px to inches").as_deref(), Some("1 inch"));
    }

    #[test]
    fn a_runaway_expression_gives_up() {
        assert_eq!(eval("10^10^10^10"), None);
    }

    #[test]
    fn approximate_results_are_flagged_not_prefixed() {
        let value = run("1/3", &context(96.0, 16.0));
        assert_eq!(
            value,
            Some(Value {
                text: "0.3333333333".into(),
                approximate: true,
                unit: String::new()
            })
        );
    }

    #[test]
    fn the_unit_is_split_from_the_number() {
        let value = run("10 ft", &context(96.0, 16.0)).map(|value| value.unit);
        assert_eq!(value.as_deref(), Some("ft"));
    }
}
