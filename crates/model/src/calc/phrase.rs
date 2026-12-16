//! Raycast's phrasings in fend's syntax: words for operators, `10K` for ten thousand, `as` for
//! `to`, and the currency symbol a query is written in, which is set aside and put back.

/// A currency symbol a query was written with, before or after its numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Currency {
    pub symbol: char,
    pub before: bool,
}

const SYMBOLS: &[char] = &[
    '$', '€', '£', '¥', '₹', '₩', '₽', '₺', '₪', '₫', '฿', '₱', '₴', '₦', '₡', '₲', '₵', '₸',
];

impl Currency {
    /// `value`'s leading number with the symbol on it.
    pub fn put(self, value: &str) -> String {
        let (sign, rest) = match value.strip_prefix('-') {
            Some(rest) => ("-", rest),
            None => ("", value),
        };
        match self.before {
            true => format!("{sign}{}{rest}", self.symbol),
            false => format!("{sign}{rest}{}", self.symbol),
        }
    }

    /// Every number in `text` with the symbol on it: `Tip 12, total 92`.
    pub fn put_all(self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() + 8);
        let mut number = String::new();
        for character in text.chars().chain(std::iter::once(' ')) {
            let numeric = character.is_ascii_digit() || (character == '.' && !number.is_empty());
            if numeric {
                number.push(character);
                continue;
            }
            if !number.is_empty() {
                out.push_str(&self.put(&number));
                number.clear();
            }
            out.push(character);
        }
        out.pop();
        out
    }
}

/// `query` with its currency symbols taken out, and the symbol, when it uses exactly one.
pub fn currency(query: &str) -> (String, Option<Currency>) {
    let mut found: Option<Currency> = None;
    let characters: Vec<char> = query.chars().collect();
    for (at, character) in characters.iter().enumerate() {
        if !SYMBOLS.contains(character) {
            continue;
        }
        let before = characters
            .get(at + 1)
            .is_some_and(|next| next.is_ascii_digit() || *next == '.');
        match found {
            Some(currency) if currency.symbol != *character => return (query.to_string(), None),
            Some(_) => {}
            None => {
                found = Some(Currency {
                    symbol: *character,
                    before,
                });
            }
        }
    }
    let bare: String = query
        .chars()
        .filter(|character| !SYMBOLS.contains(character))
        .collect();
    (bare, found)
}

/// Words people type for operators, and names fend spells differently.
const WORDS: &[(&str, &str)] = &[
    ("square root of", "sqrt"),
    ("square root", "sqrt"),
    ("cube root of", "cbrt"),
    ("cube root", "cbrt"),
    ("to the power of", "^"),
    ("raised to", "^"),
    ("power", "^"),
    ("multiplied by", "*"),
    ("divided by", "/"),
    ("times", "*"),
    ("plus", "+"),
    ("minus", "-"),
    ("squared", "^2"),
    ("cubed", "^3"),
    ("modulo", "mod"),
    ("as improper", "to fraction"),
    ("as fraction", "to fraction"),
    ("as mixed", "to mixed_fraction"),
    ("to mixed", "to mixed_fraction"),
    ("to improper", "to fraction"),
    ("as", "to"),
    ("us legal cups", "legalcups"),
    ("us legal cup", "legalcup"),
    ("legal cups", "legalcups"),
    ("legal cup", "legalcup"),
    ("speed of light", "c"),
    ("astronomical units", "au"),
    ("astronomical unit", "au"),
];

/// `query` in fend's syntax.
pub fn rewrite(query: &str) -> String {
    let mut text = query
        .replace(['−', '–'], "-")
        .replace('·', "*")
        .replace('′', "'")
        .replace('″', "\"");
    for (words, with) in WORDS {
        text = replace_phrase(&text, words, with);
    }
    text = times_x(&text);
    text = reciprocal_trig(&text);
    thousands(&text)
}

/// Whether a query asks for its answer in another base, where grouping would mislead.
pub fn asks_for_base(query: &str) -> bool {
    let lower = query.to_ascii_lowercase();
    [
        "base", "hex", "binary", "octal", "bin", "oct", "0x", "0b", "0o",
    ]
    .iter()
    .any(|word| contains_phrase(&lower, word) || lower.contains(&format!(" {word}")))
}

/// A conversion's two sides: `10ft in m` is `("10ft", "m")`.
pub fn split_conversion(query: &str) -> Option<(&str, &str)> {
    let lower = query.to_ascii_lowercase();
    for word in [" in ", " to ", " as "] {
        if let Some(at) = lower.rfind(word) {
            let (from, to) = (query[..at].trim(), query[at + word.len()..].trim());
            if !from.is_empty() && !to.is_empty() {
                return Some((from, to));
            }
        }
    }
    None
}

/// Whether `text` holds `phrase` as whole words, ignoring ASCII case.
pub fn contains_phrase(text: &str, phrase: &str) -> bool {
    find_phrase(text, phrase, 0).is_some()
}

/// Where `phrase` first stands as whole words in `text` at or after `from`, ignoring ASCII case.
pub fn find_phrase(text: &str, phrase: &str, from: usize) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    let phrase = phrase.to_ascii_lowercase();
    let mut start = from;
    while let Some(found) = lower.get(start..)?.find(&phrase) {
        let at = start + found;
        let end = at + phrase.len();
        let open = !lower[..at].chars().next_back().is_some_and(word_character);
        let close = !lower[end..].chars().next().is_some_and(word_character);
        let edges_are_words =
            phrase.starts_with(word_character) && phrase.ends_with(word_character);
        if !edges_are_words || (open && close) {
            return Some(at);
        }
        start = at + phrase.chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// `text` with every whole-word `phrase` replaced, ignoring ASCII case.
pub fn replace_phrase(text: &str, phrase: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = 0;
    while let Some(at) = find_phrase(text, phrase, rest) {
        out.push_str(&text[rest..at]);
        out.push(' ');
        out.push_str(with);
        out.push(' ');
        rest = at + phrase.len();
    }
    out.push_str(&text[rest..]);
    out
}

/// `3 x 4` is a product, though `x` alone is no operator to fend.
fn times_x(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (at, character) in characters.iter().enumerate() {
        let is_x = matches!(character, 'x' | 'X');
        let before = characters[..at]
            .iter()
            .rev()
            .find(|character| !character.is_whitespace());
        let after = characters[at + 1..]
            .iter()
            .find(|character| !character.is_whitespace());
        let spaced = characters
            .get(at.wrapping_sub(1))
            .is_some_and(|c| c.is_whitespace())
            && characters.get(at + 1).is_some_and(|c| c.is_whitespace());
        let operand = |character: Option<&char>| {
            character
                .is_some_and(|character| character.is_ascii_digit() || ")(".contains(*character))
        };
        if is_x && spaced && operand(before) && operand(after) {
            out.push('*');
        } else {
            out.push(*character);
        }
    }
    out
}

/// fend has no `cot`, `csc` or `sec`: they become the reciprocal of the function it has.
/// `sec` only with parentheses, since `5 sec` is five seconds.
fn reciprocal_trig(text: &str) -> String {
    let mut text = text.to_string();
    for (name, of) in [("cot", "tan"), ("csc", "sin"), ("sec", "cos")] {
        let lower = text.to_ascii_lowercase();
        let Some(at) = find_phrase(&lower, name, 0) else {
            continue;
        };
        let rest = lower[at + name.len()..].trim_start();
        if rest.starts_with('(') {
            text = format!("{}1/{of}{}", &text[..at], &text[text.len() - rest.len()..]);
        } else if name != "sec" {
            let argument: String = rest
                .chars()
                .take_while(|character| !character.is_whitespace() && !"+-*/^".contains(*character))
                .collect();
            let after = &text[text.len() - rest.len() + argument.len()..];
            text = format!("{}(1/{of}({argument})){after}", &text[..at]);
        }
    }
    text
}

/// `10K` is ten thousand, as `10k` is to fend: Raycast reads a capital K after digits the same.
fn thousands(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    characters
        .iter()
        .enumerate()
        .map(|(at, character)| {
            let after_digit = at > 0 && characters[at - 1].is_ascii_digit();
            let alone = !characters
                .get(at + 1)
                .is_some_and(|next| next.is_alphanumeric());
            match *character == 'K' && after_digit && alone {
                true => 'k',
                false => *character,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_become_operators() {
        assert_eq!(
            rewrite("2 power 10").split_whitespace().collect::<String>(),
            "2^10"
        );
        assert_eq!(rewrite("3 x 4"), "3 * 4");
        assert_eq!(
            rewrite("10 times 2").split_whitespace().collect::<String>(),
            "10*2"
        );
        assert_eq!(rewrite("max x"), "max x");
        assert_eq!(rewrite("10K"), "10k");
        assert_eq!(rewrite("300 K"), "300 K");
    }

    #[test]
    fn words_inside_other_words_stay() {
        assert_eq!(rewrite("5 tablespoons"), "5 tablespoons");
        assert_eq!(rewrite("1 mile to km"), "1 mile to km");
    }

    #[test]
    fn reciprocal_trig_is_spelled_out() {
        assert_eq!(rewrite("cot(1)"), "1/tan(1)");
        assert_eq!(rewrite("csc 2 + 1"), "(1/sin(2)) + 1");
        assert_eq!(rewrite("5 sec"), "5 sec");
    }

    #[test]
    fn a_currency_symbol_is_set_aside_once() {
        assert_eq!(
            currency("$80 + $5"),
            (
                "80 + 5".into(),
                Some(Currency {
                    symbol: '$',
                    before: true
                })
            )
        );
        assert_eq!(
            currency("80€").1.map(|currency| currency.before),
            Some(false)
        );
        assert_eq!(currency("$5 + €5").1, None);
        let dollar = Currency {
            symbol: '$',
            before: true,
        };
        assert_eq!(dollar.put("-12.5"), "-$12.5");
        assert_eq!(dollar.put_all("Tip 12, total 92.5"), "Tip $12, total $92.5");
    }

    #[test]
    fn a_conversion_splits_at_its_last_word() {
        assert_eq!(split_conversion("10ft in m"), Some(("10ft", "m")));
        assert_eq!(split_conversion("2 + 2"), None);
    }
}
