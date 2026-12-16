//! Functions over a list, which fend can't read since its comma groups digits: `min(3, 5)`,
//! `sum(1, 2, 3)`, `gcd(48, 18)`, `round(123.456, -1)`, `max(2 hours 30 min, 200 min)`. The
//! innermost call is worked out and put back as a number until none is left.

use std::cmp::Ordering;

use fend_core::Context;

use super::phrase::{find_phrase, rewrite};
use super::{Worked, engine};

const FUNCTIONS: &[&str] = &[
    "min", "max", "sum", "avg", "average", "mean", "median", "gcd", "lcm", "round",
];

/// The answer to `query` once its list functions are worked out, or None where it has none.
pub(super) fn work(query: &str, context: &Context) -> Option<Worked> {
    let mut text = query.to_string();
    let mut changed = false;
    while let Some((start, name, open, close)) = innermost(&text) {
        let arguments: Vec<&str> = text[open + 1..close].split(',').map(str::trim).collect();
        if arguments.len() < 2 && name != "sum" {
            break;
        }
        let result = call(name, &arguments, context)?;
        text = format!("{}({result}){}", &text[..start], &text[close + 1..]);
        changed = true;
    }
    if !changed {
        return None;
    }
    engine::run(&rewrite(&text), context).map(Worked::of)
}

/// The first list call in `text` with no other list call inside it: where its name starts, the
/// name, and its parentheses.
fn innermost(text: &str) -> Option<(usize, &'static str, usize, usize)> {
    let mut best: Option<(usize, &'static str, usize, usize)> = None;
    for name in FUNCTIONS {
        let mut from = 0;
        while let Some(at) = find_phrase(text, name, from) {
            from = at + name.len();
            let open = at
                + name.len()
                + (text[at + name.len()..].len() - text[at + name.len()..].trim_start().len());
            if !text[open..].starts_with('(') {
                continue;
            }
            let close = matching(text, open)?;
            let inner = &text[open + 1..close];
            let nested = FUNCTIONS.iter().any(|other| {
                find_phrase(inner, other, 0)
                    .is_some_and(|at| inner[at + other.len()..].trim_start().starts_with('('))
            });
            if !nested && best.is_none_or(|(start, ..)| at < start) {
                best = Some((at, name, open, close));
            }
        }
    }
    best
}

/// The parenthesis closing the one at `open`.
fn matching(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (at, character) in text[open..].char_indices() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(open + at);
                }
            }
            _ => {}
        }
    }
    None
}

fn call(name: &str, arguments: &[&str], context: &Context) -> Option<String> {
    let values: Vec<String> = arguments
        .iter()
        .map(|argument| engine::run(&rewrite(argument), context).map(|value| value.text))
        .collect::<Option<_>>()?;
    match name {
        "min" | "max" => {
            let mut best = values.first()?.clone();
            for value in &values[1..] {
                let order = compare(value, &best, context)?;
                if (name == "min" && order == Ordering::Less)
                    || (name == "max" && order == Ordering::Greater)
                {
                    best = value.clone();
                }
            }
            Some(best)
        }
        "sum" => Some(joined(&values, context)?),
        "avg" | "average" | "mean" => {
            let sum = joined(&values, context)?;
            Some(engine::run(&format!("({sum}) / {}", values.len()), context)?.text)
        }
        "median" => {
            let mut sorted = values;
            let mut failed = false;
            sorted.sort_by(|a, b| {
                compare(a, b, context).unwrap_or_else(|| {
                    failed = true;
                    Ordering::Equal
                })
            });
            if failed {
                return None;
            }
            let middle = sorted.len() / 2;
            match sorted.len() % 2 {
                1 => Some(sorted[middle].clone()),
                _ => Some(
                    engine::run(
                        &format!("(({}) + ({})) / 2", sorted[middle - 1], sorted[middle]),
                        context,
                    )?
                    .text,
                ),
            }
        }
        "gcd" | "lcm" => {
            let numbers: Vec<u128> = values
                .iter()
                .map(|value| value.parse::<u128>().ok())
                .collect::<Option<_>>()?;
            let result = numbers
                .iter()
                .skip(1)
                .try_fold(numbers[0], |acc, &next| match name {
                    "gcd" => Some(gcd(acc, next)),
                    _ => (acc / gcd(acc, next).max(1)).checked_mul(next),
                })?;
            Some(result.to_string())
        }
        "round" => {
            let places = values.get(1)?.parse::<i32>().ok()?;
            let scale = format!("10^({places})");
            Some(
                engine::run(
                    &format!("round(({}) * {scale}) / {scale}", values[0]),
                    context,
                )?
                .text,
            )
        }
        _ => None,
    }
}

/// `a` and `b` ordered, through fend so units compare: `2 hours 30 min` is less than `200 min`.
fn compare(a: &str, b: &str, context: &Context) -> Option<Ordering> {
    let difference = engine::run(&format!("({a}) - ({b})"), context)?;
    let number: f64 = difference.text.split_whitespace().next()?.parse().ok()?;
    number.partial_cmp(&0.0)
}

fn joined(values: &[String], context: &Context) -> Option<String> {
    let sum = values
        .iter()
        .map(|value| format!("({value})"))
        .collect::<Vec<_>>()
        .join(" + ");
    Some(engine::run(&sum, context)?.text)
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use crate::calc::{Calculator, Options};

    fn shown(query: &str) -> Option<String> {
        Calculator::new(Options::default())
            .answer(query)
            .map(|answer| answer.shown)
    }

    #[test]
    fn lists_are_worked_out() {
        assert_eq!(shown("min(3, 5)").as_deref(), Some("3"));
        assert_eq!(shown("sum(1, 2, 3)").as_deref(), Some("6"));
        assert_eq!(shown("avg(1, 2, 3, 4)").as_deref(), Some("2.5"));
        assert_eq!(shown("median(5, 1, 3)").as_deref(), Some("3"));
        assert_eq!(shown("gcd(48, 18)").as_deref(), Some("6"));
        assert_eq!(shown("lcm(4, 6)").as_deref(), Some("12"));
        assert_eq!(shown("round(123.456, -1)").as_deref(), Some("120"));
        assert_eq!(shown("round(123.456, 2)").as_deref(), Some("123.46"));
    }

    #[test]
    fn lists_nest_and_compare_units() {
        assert_eq!(
            shown("max(2 hours 30 min, 200 min)").as_deref(),
            Some("200 mins")
        );
        assert_eq!(shown("max(1, min(5, 7)) * 2").as_deref(), Some("10"));
    }
}
