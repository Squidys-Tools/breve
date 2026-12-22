//! A snippet's dynamic placeholders, in Raycast's spelling: `{clipboard}`, `{cursor}`, `{date}`,
//! `{time}`, `{datetime}`, `{day}`, `{uuid}`, `{argument}` and `{snippet}`, with their attributes
//! (`offset="+3d"`) and modifiers (`| uppercase`). Braces that spell none of these are text.

use jiff::Zoned;

use super::date;

/// What the placeholders are filled from.
pub struct Sources<'a> {
    pub now: &'a Zoned,
    pub hour_24: bool,
    /// The text copied `n` copies ago; 0 is what is on the clipboard.
    pub clipboard: &'a dyn Fn(usize) -> Option<String>,
    /// Another snippet's text, by its name.
    pub snippet: &'a dyn Fn(&str) -> Option<String>,
    /// What was given for the argument of this name.
    pub argument: &'a dyn Fn(&str) -> Option<String>,
    pub uuid: &'a dyn Fn() -> String,
}

/// A snippet ready to be typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filled {
    pub text: String,
    /// Where `{cursor}` was, in bytes of `text`.
    pub cursor: Option<usize>,
}

/// Something to ask for before the snippet can be filled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Argument {
    pub name: String,
    pub default: Option<String>,
    /// The only answers it takes, if it lists any.
    pub options: Vec<String>,
}

/// The name an `{argument}` without one goes by.
const UNNAMED: &str = "Argument";

/// The placeholders the editor offers, and what each says it is.
pub const OFFERED: [(&str, &str); 7] = [
    ("Clipboard", "{clipboard}"),
    ("Cursor", "{cursor}"),
    ("Date", "{date}"),
    ("Time", "{time}"),
    ("Day", "{day}"),
    ("Argument", "{argument name=\"name\"}"),
    ("UUID", "{uuid}"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Text(String),
    Tag(Tag),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Tag {
    /// As it stands in the snippet, braces and all.
    written: String,
    kind: Kind,
    attributes: Vec<(String, String)>,
    modifiers: Vec<Modifier>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Clipboard,
    Cursor,
    Date,
    Time,
    DateTime,
    Day,
    Uuid,
    Argument,
    Snippet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modifier {
    Uppercase,
    Lowercase,
    Trim,
    PercentEncode,
    JsonStringify,
    /// Turns off formatting snippets never have.
    Raw,
}

impl Modifier {
    fn named(name: &str) -> Option<Modifier> {
        Some(match name {
            "uppercase" => Modifier::Uppercase,
            "lowercase" => Modifier::Lowercase,
            "trim" => Modifier::Trim,
            "percent-encode" => Modifier::PercentEncode,
            "json-stringify" => Modifier::JsonStringify,
            "raw" => Modifier::Raw,
            _ => return None,
        })
    }

    fn apply(self, value: String) -> String {
        match self {
            Modifier::Uppercase => value.to_uppercase(),
            Modifier::Lowercase => value.to_lowercase(),
            Modifier::Trim => value.trim().to_owned(),
            Modifier::PercentEncode => percent_encoded(&value),
            Modifier::JsonStringify => serde_json::Value::String(value).to_string(),
            Modifier::Raw => value,
        }
    }
}

fn percent_encoded(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

impl Tag {
    fn attribute(&self, name: &str) -> Option<&str> {
        (self.attributes.iter()).find_map(|(key, value)| (key == name).then_some(value.as_str()))
    }

    fn argument(&self) -> Argument {
        let options = self.attribute("options").unwrap_or_default().split(',');
        Argument {
            name: self.attribute("name").unwrap_or(UNNAMED).to_owned(),
            default: self.attribute("default").map(str::to_owned),
            options: (options.map(str::trim))
                .filter(|option| !option.is_empty())
                .map(str::to_owned)
                .collect(),
        }
    }

    /// Read what is between a pair of braces.
    fn parse(inside: &str) -> Option<Tag> {
        let mut parts = split_quoted(inside, '|').into_iter();
        let head = parts.next()?;
        let mut words = split_quoted(head.trim(), ' ').into_iter();
        let kind = match words.next()? {
            "clipboard" => Kind::Clipboard,
            "cursor" => Kind::Cursor,
            "date" => Kind::Date,
            "time" => Kind::Time,
            "datetime" => Kind::DateTime,
            "day" => Kind::Day,
            "uuid" => Kind::Uuid,
            "argument" => Kind::Argument,
            "snippet" => Kind::Snippet,
            _ => return None,
        };
        let attributes = words
            .filter(|word| !word.is_empty())
            .map(|word| {
                let (key, value) = word.split_once('=')?;
                Some((key.to_owned(), unquoted(value).to_owned()))
            })
            .collect::<Option<Vec<_>>>()?;
        let modifiers = parts
            .map(|name| Modifier::named(name.trim()))
            .collect::<Option<Vec<_>>>()?;
        Some(Tag {
            written: format!("{{{inside}}}"),
            kind,
            attributes,
            modifiers,
        })
    }

    /// What it stands for; None leaves it as it was written.
    fn value(&self, from: &Sources) -> Option<String> {
        let when = || date::shifted(from.now, self.attribute("offset").unwrap_or_default());
        let formatted = |default: &str| {
            let pattern = self.attribute("format").unwrap_or(default);
            Some(date::format(&when()?, pattern))
        };
        let time = if from.hour_24 { "HH:mm" } else { "h:mm a" };
        let value = match self.kind {
            Kind::Clipboard => {
                let back = match self.attribute("offset") {
                    Some(offset) => offset.parse().ok()?,
                    None => 0,
                };
                (from.clipboard)(back).unwrap_or_default()
            }
            Kind::Cursor => String::new(),
            Kind::Date => formatted("d MMM yyyy")?,
            Kind::Time => formatted(time)?,
            Kind::DateTime => formatted(&format!("d MMM yyyy 'at' {time}"))?,
            Kind::Day => formatted("EEEE")?,
            Kind::Uuid => (from.uuid)(),
            Kind::Argument => {
                let argument = self.argument();
                (from.argument)(&argument.name)
                    .filter(|given| !given.is_empty())
                    .or(argument.default)
                    .unwrap_or_default()
            }
            Kind::Snippet => (from.snippet)(self.attribute("name")?)?,
        };
        Some((self.modifiers.iter()).fold(value, |value, modifier| modifier.apply(value)))
    }
}

fn unquoted(value: &str) -> &str {
    (value.strip_prefix('"').and_then(|v| v.strip_suffix('"'))).unwrap_or(value)
}

/// Split at `separator` outside double quotes.
fn split_quoted(text: &str, separator: char) -> Vec<&str> {
    let mut quoted = false;
    text.split(|c: char| {
        quoted ^= c == '"';
        c == separator && !quoted
    })
    .collect()
}

/// Where the brace closing the one at the start of `text` is, outside double quotes.
fn closing(text: &str) -> Option<usize> {
    let mut quoted = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            '"' => quoted = !quoted,
            '}' if !quoted => return Some(at),
            '{' | '\n' if !quoted => return None,
            _ => {}
        }
    }
    None
}

fn pieces(text: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        plain.push_str(&rest[..open]);
        rest = &rest[open..];
        let tag = closing(rest).and_then(|end| Some((end, Tag::parse(&rest[1..end])?)));
        match tag {
            Some((end, tag)) => {
                if !plain.is_empty() {
                    pieces.push(Piece::Text(std::mem::take(&mut plain)));
                }
                pieces.push(Piece::Tag(tag));
                rest = &rest[end + 1..];
            }
            None => {
                plain.push('{');
                rest = &rest[1..];
            }
        }
    }
    plain.push_str(rest);
    if !plain.is_empty() {
        pieces.push(Piece::Text(plain));
    }
    pieces
}

/// Where each placeholder is in `text`, for the editor to colour.
pub fn spans(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut spans = Vec::new();
    let mut at = 0;
    while let Some(open) = text[at..].find('{').map(|open| at + open) {
        let end = closing(&text[open..]).map(|end| open + end);
        match end.filter(|end| Tag::parse(&text[open + 1..*end]).is_some()) {
            Some(end) => {
                spans.push(open..end + 1);
                at = end + 1;
            }
            None => at = open + 1,
        }
    }
    spans
}

/// Put in the snippets `text` names. One of those that names others keeps those as text, so two
/// naming each other end.
fn with_snippets(text: &str, snippet: &dyn Fn(&str) -> Option<String>) -> Vec<Piece> {
    let nested = |piece: Piece| match piece {
        Piece::Tag(tag) if tag.kind == Kind::Snippet => Piece::Text(tag.written),
        Piece::Tag(_) | Piece::Text(_) => piece,
    };
    let mut all = Vec::new();
    for piece in pieces(text) {
        let named = match &piece {
            Piece::Tag(tag) if tag.kind == Kind::Snippet && tag.modifiers.is_empty() => {
                tag.attribute("name").and_then(snippet)
            }
            Piece::Tag(_) | Piece::Text(_) => None,
        };
        match named {
            Some(text) => all.extend(pieces(&text).into_iter().map(nested)),
            None => all.push(piece),
        }
    }
    all
}

/// What `text` asks for before it can be filled, each name once.
pub fn arguments(text: &str, snippet: &dyn Fn(&str) -> Option<String>) -> Vec<Argument> {
    let mut arguments: Vec<Argument> = Vec::new();
    for piece in with_snippets(text, snippet) {
        let Piece::Tag(tag) = piece else {
            continue;
        };
        if tag.kind != Kind::Argument {
            continue;
        }
        let argument = tag.argument();
        match arguments.iter_mut().find(|a| a.name == argument.name) {
            // A name used twice may say its default or options in either place.
            Some(known) => {
                known.default = known.default.take().or(argument.default);
                if known.options.is_empty() {
                    known.options = argument.options;
                }
            }
            None => arguments.push(argument),
        }
    }
    arguments
}

/// `text` with every placeholder filled.
pub fn fill(text: &str, from: &Sources) -> Filled {
    let mut filled = Filled::default();
    for piece in with_snippets(text, from.snippet) {
        match piece {
            Piece::Text(text) => filled.text.push_str(&text),
            Piece::Tag(tag) => {
                if tag.kind == Kind::Cursor {
                    filled.cursor.get_or_insert(filled.text.len());
                }
                let value = tag.value(from).unwrap_or(tag.written);
                filled.text.push_str(&value);
            }
        }
    }
    filled
}
