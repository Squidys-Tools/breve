//! Percentages the way people use them with money: tips, VAT and tax, discounts, rises and
//! falls, splitting a bill, a share as a percentage, and compound interest. Each is a fend
//! expression, so units and fractions work inside them too.

use fend_core::Context;

use super::phrase::{contains_phrase, find_phrase, rewrite};
use super::{Worked, engine};

/// The answer to a money phrasing in `query`, or None where it has none.
pub(super) fn work(query: &str, context: &Context) -> Option<Worked> {
    let (query, ways) = split_ways(query);
    let worked = percent_phrase(&query, context)
        .or_else(|| compound(&query, context))
        .or_else(|| share(&query, context))
        .or_else(|| {
            ways.is_some()
                .then(|| engine::run(&rewrite(&query), context).map(Worked::of))
                .flatten()
        })?;
    match ways {
        Some(ways) => {
            let each = engine::run(&format!("({}) / {ways}", worked.value), context)?;
            Some(Worked {
                value: rounded(&each.text, context),
                approximate: false,
                detail: Some(format!("Total {}", worked.value)),
            })
        }
        None => Some(worked),
    }
}

/// `25% off 60 split 3`: the query without its split, and how many ways.
fn split_ways(query: &str) -> (String, Option<u32>) {
    let Some(at) = find_phrase(query, "split", 0) else {
        return (query.to_string(), None);
    };
    let ways = query[at + "split".len()..]
        .trim()
        .trim_end_matches("ways")
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|ways| *ways > 0);
    match ways {
        Some(ways) => (query[..at].trim().to_string(), Some(ways)),
        None => (query.to_string(), None),
    }
}

/// `15% tip on 80`, `20% vat in 120`, `20% off 80`, `15% decrease from 813`, `100 + 10%`.
fn percent_phrase(query: &str, context: &Context) -> Option<Worked> {
    if let Some((amount, percent)) = trailing_percent(query) {
        let sign = amount.trim_end().chars().last()?;
        let base = amount.trim_end()[..amount.trim_end().len() - 1].trim();
        let factor = match sign {
            '+' => format!("(1 + ({percent})/100)"),
            '-' => format!("(1 - ({percent})/100)"),
            '*' => format!("(({percent})/100)"),
            _ => return None,
        };
        return value(&format!("({}) * {factor}", rewrite(base)), context);
    }
    let (percent, rest) = leading_percent(query)?;
    let percent = format!("(({percent})/100)");
    let (word, amount) = [
        "tip on",
        "tip",
        "vat in",
        "vat on",
        "vat",
        "tax in",
        "tax on",
        "tax",
        "off",
        "discount on",
        "increase from",
        "increase on",
        "decrease from",
        "decrease on",
        "of",
    ]
    .iter()
    .find_map(|word| {
        let lower = rest.to_ascii_lowercase();
        lower
            .starts_with(word)
            .then(|| (*word, rest[word.len()..].trim()))
    })?;
    if amount.is_empty() {
        return None;
    }
    let amount = format!("({})", rewrite(amount));
    let part = engine::run(&format!("{amount} * {percent}"), context)?;
    let part = rounded(&part.text, context);
    match word {
        "tip on" | "tip" => Some(Worked {
            detail: Some(format!("Tip {part}")),
            ..value(&format!("{amount} * (1 + {percent})"), context)?
        }),
        "vat in" | "tax in" => {
            let net = engine::run(&format!("{amount} / (1 + {percent})"), context)?;
            Some(Worked {
                detail: Some(format!("Before tax {}", rounded(&net.text, context))),
                ..value(&format!("{amount} - {amount} / (1 + {percent})"), context)?
            })
        }
        "vat on" | "vat" | "tax on" | "tax" => Some(Worked {
            detail: Some(format!("Tax {part}")),
            ..value(&format!("{amount} * (1 + {percent})"), context)?
        }),
        "off" | "discount on" => Some(Worked {
            detail: Some(format!("You save {part}")),
            ..value(&format!("{amount} * (1 - {percent})"), context)?
        }),
        "increase from" | "increase on" => Some(Worked {
            detail: Some(format!("Up {part}")),
            ..value(&format!("{amount} * (1 + {percent})"), context)?
        }),
        "decrease from" | "decrease on" => Some(Worked {
            detail: Some(format!("Down {part}")),
            ..value(&format!("{amount} * (1 - {percent})"), context)?
        }),
        _ => value(&format!("{amount} * {percent}"), context),
    }
}

/// `15% tip on 80` as `("15", "tip on 80")`.
fn leading_percent(query: &str) -> Option<(&str, &str)> {
    let at = query.find('%')?;
    let number = query[..at].trim();
    let rest = query[at + 1..].trim();
    let plain = number.parse::<f64>().is_ok();
    (plain && !rest.is_empty()).then_some((number, rest))
}

/// `100 + 10%` as `("100 +", "10")`, where the query ends in a percentage.
fn trailing_percent(query: &str) -> Option<(&str, &str)> {
    let body = query.trim().strip_suffix('%')?;
    let start = body
        .char_indices()
        .rev()
        .find(|(_, character)| !(character.is_ascii_digit() || *character == '.'))
        .map_or(0, |(at, character)| at + character.len_utf8());
    let percent = &body[start..];
    let amount = &body[..start];
    let operator = amount.trim_end().chars().last()?;
    ("+-*".contains(operator) && !percent.is_empty() && amount.trim_end().len() > 1)
        .then_some((amount, percent))
}

/// `750 m as % of 3 km`, `what % of 80 is 20`, `1/8 is what %`.
fn share(query: &str, context: &Context) -> Option<Worked> {
    let lower = query.to_ascii_lowercase();
    let (part, whole) = if let Some(at) = [
        "as % of",
        "as a % of",
        "as a percentage of",
        "is what % of",
        "is what percent of",
    ]
    .iter()
    .find_map(|phrase| lower.find(phrase).map(|at| (at, phrase.len())))
    {
        (query[..at.0].trim(), Some(query[at.0 + at.1..].trim()))
    } else if let Some(rest) = lower.strip_prefix("what % of ") {
        let at = find_phrase(rest, "is", 0)?;
        let offset = query.len() - rest.len();
        (
            query[offset + at + 2..].trim(),
            Some(query[offset..offset + at].trim()),
        )
    } else {
        let part = lower
            .strip_suffix("is what %")
            .or_else(|| lower.strip_suffix("as %"))?;
        (query[..part.len()].trim(), None)
    };
    let expression = match whole {
        Some(whole) => format!("({}) / ({}) to %", rewrite(part), rewrite(whole)),
        None => format!("({}) to %", rewrite(part)),
    };
    engine::run(&expression, context).map(Worked::of)
}

/// `1000 at 5% for 10 years compounded monthly`: the balance, and the interest under it.
fn compound(query: &str, context: &Context) -> Option<Worked> {
    let lower = query.to_ascii_lowercase();
    let at = find_phrase(&lower, "at", 0)?;
    let principal = query[..at].trim();
    let rest = &lower[at + 2..];
    let percent_at = rest.find('%')?;
    let rate = rest[..percent_at].trim().parse::<f64>().ok()?;
    let rest = rest[percent_at + 1..].trim();
    let rest = rest.strip_prefix("for")?.trim();
    let years_end =
        rest.find(|character: char| !(character.is_ascii_digit() || character == '.'))?;
    let years = rest[..years_end].trim().parse::<f64>().ok()?;
    let unit = rest[years_end..].trim();
    let (span, rest) = unit.split_once(' ').unwrap_or((unit, ""));
    let years = match span {
        "year" | "years" | "yr" | "yrs" | "y" => years,
        "month" | "months" => years / 12.0,
        _ => return None,
    };
    let periods = if contains_phrase(rest, "monthly") {
        12.0
    } else if contains_phrase(rest, "quarterly") {
        4.0
    } else if contains_phrase(rest, "weekly") {
        52.0
    } else if contains_phrase(rest, "daily") {
        365.0
    } else if rest.is_empty()
        || contains_phrase(rest, "annually")
        || contains_phrase(rest, "yearly")
    {
        1.0
    } else {
        return None;
    };
    let principal = rewrite(principal);
    let balance = format!("({principal}) * (1 + {rate}/100/{periods})^({periods} * {years})");
    let interest = engine::run(&format!("{balance} - ({principal})"), context)?;
    Some(Worked {
        detail: Some(format!("Interest {}", rounded(&interest.text, context))),
        ..value(&balance, context)?
    })
}

/// A money amount to the cent.
fn value(expression: &str, context: &Context) -> Option<Worked> {
    let worked = engine::run(expression, context)?;
    Some(Worked {
        value: rounded(&worked.text, context),
        approximate: false,
        detail: None,
    })
}

/// `text` to two decimal places where it has more, and as it is where it has a unit.
fn rounded(text: &str, context: &Context) -> String {
    let Ok(number) = text.parse::<f64>() else {
        return text.to_string();
    };
    if (number * 100.0).fract() == 0.0 {
        return text.to_string();
    }
    engine::run(&format!("round(({text}) * 100) / 100"), context)
        .map_or_else(|| text.to_string(), |value| value.text)
}

#[cfg(test)]
mod tests {
    use crate::calc::{Calculator, Options};

    fn answer(query: &str) -> Option<(String, Option<String>)> {
        Calculator::new(Options::default())
            .answer(query)
            .map(|answer| (answer.shown, answer.detail))
    }

    fn shown(query: &str) -> Option<String> {
        answer(query).map(|(shown, _)| shown)
    }

    #[test]
    fn tips_tax_and_discounts() {
        assert_eq!(
            answer("15% tip on $80"),
            Some(("$92".into(), Some("Tip $12".into())))
        );
        assert_eq!(
            answer("20% vat in 120"),
            Some(("20".into(), Some("Before tax 100".into())))
        );
        assert_eq!(
            answer("20% vat on 100"),
            Some(("120".into(), Some("Tax 20".into())))
        );
        assert_eq!(
            answer("20% off 80"),
            Some(("64".into(), Some("You save 16".into())))
        );
        assert_eq!(shown("15% decrease from 813").as_deref(), Some("691.05"));
        assert_eq!(shown("52% of 900").as_deref(), Some("468"));
    }

    #[test]
    fn a_percentage_after_an_amount_scales_it() {
        assert_eq!(shown("100 + 10%").as_deref(), Some("110"));
        assert_eq!(shown("100 - 10%").as_deref(), Some("90"));
        assert_eq!(shown("80 * 15%").as_deref(), Some("12"));
    }

    #[test]
    fn a_bill_splits() {
        assert_eq!(
            answer("25% off $60 split 3"),
            Some(("$15".into(), Some("Total $45".into())))
        );
        assert_eq!(shown("100 split 3").as_deref(), Some("33.33"));
    }

    #[test]
    fn a_share_as_a_percentage() {
        assert_eq!(shown("750 m as % of 3 km").as_deref(), Some("25%"));
        assert_eq!(shown("1/8 is what %").as_deref(), Some("12.5%"));
        assert_eq!(shown("what % of 80 is 20").as_deref(), Some("25%"));
    }

    #[test]
    fn compound_interest() {
        assert_eq!(
            answer("$1000 at 5% for 10 years compounded annually"),
            Some(("$1,628.89".into(), Some("Interest $628.89".into())))
        );
        assert_eq!(
            shown("1000 at 12% for 1 year compounded monthly").as_deref(),
            Some("1,126.83")
        );
    }
}
