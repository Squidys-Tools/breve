use jiff::Zoned;

use super::expand::{Key, Match, Typed, Watched, When, caught_up, grown};
use super::placeholder::{Filled, OFFERED, Sources, arguments, fill, spans};
use super::*;

fn snippet(name: &str, text: &str, keyword: &str) -> Snippet {
    Snippet {
        name: name.into(),
        text: text.into(),
        keyword: (!keyword.is_empty()).then(|| keyword.into()),
    }
}

fn typed(watched: &Watched, text: &str) -> Option<Match> {
    let mut typed = Typed::default();
    (text.chars()).fold(None, |_, c| typed.key(Key::Char(c), watched))
}

fn watched(keywords: &[&str], when: When) -> Watched {
    Watched::new(keywords.iter().map(|&k| k.into()).collect(), when)
}

fn found(keyword: &str, delimiter: Option<char>) -> Option<Match> {
    Some(Match {
        keyword: keyword.into(),
        delimiter,
    })
}

#[test]
fn a_raycast_export_reads_and_writes_back() {
    let json = r#"[{"name":"Mail","text":"me@example.com","keyword":"@@"},
        {"name":"Bye","text":"Best,\nMe","type":"text"}]"#;
    let library = Library::new(parse(json).unwrap());
    assert_eq!(library.by_keyword("@@").unwrap().1.name, "Mail");
    let again = parse(&library.to_json()).unwrap();
    assert_eq!(
        again,
        [
            snippet("Bye", "Best,\nMe", ""),
            snippet("Mail", "me@example.com", "@@")
        ]
    );
    assert_eq!(parse("{\"not\": \"a list\"}"), None);
}

#[test]
fn an_import_keeps_what_is_here_and_drops_a_taken_keyword() {
    let mut library = Library::new(vec![snippet("Mail", "a@b.c", "@@")]);
    let done = library.import(vec![
        snippet("Mail", "a@b.c", "@@"),
        snippet("Work mail", "w@b.c", "@@"),
        snippet("Spaced", "x", "a b"),
        snippet("Sig", "Me", ";sig"),
    ]);
    assert_eq!(
        done,
        Imported {
            added: 3,
            known: 1,
            without_keyword: 2
        }
    );
    assert_eq!(library.len(), 4);
    assert_eq!(library.by_keyword("@@").unwrap().1.name, "Mail");
    assert_eq!(library.named("work MAIL").unwrap().keyword, None);
}

#[test]
fn a_snippet_is_saved_only_when_it_can_be_used() {
    let mut library = Library::default();
    let id = library.save(snippet("Mail", "a@b.c", "@@"), None).unwrap();
    let refused = |snippet, id| library.problem(&snippet, id);
    assert_eq!(refused(snippet(" ", "x", ""), None), Some(Problem::NoName));
    assert_eq!(refused(snippet("x", "", ""), None), Some(Problem::NoText));
    assert_eq!(
        refused(snippet("x", "x", "a\"b"), None),
        Some(Problem::BadKeyword)
    );
    assert_eq!(
        refused(snippet("x", "x", "@@"), None),
        Some(Problem::KeywordTaken("Mail".into()))
    );
    assert_eq!(refused(snippet("Mail", "new", "@@"), Some(id)), None);
    let copy = library.duplicate(id).unwrap();
    assert_eq!(library.get(copy), Some(&snippet("Mail copy", "a@b.c", "")));
    library.remove(id);
    assert_eq!(library.keywords(), Vec::<String>::new());
}

#[test]
fn a_search_puts_names_and_keywords_before_text() {
    let library = Library::new(vec![
        snippet("Address", "1 Mail Street", ""),
        snippet("Mail", "a@b.c", "@@"),
        snippet("Sign off", "Best", ";bye"),
    ]);
    let names = |query| -> Vec<&str> {
        (library.matching(query).into_iter())
            .map(|(_, snippet)| snippet.name.as_str())
            .collect()
    };
    assert_eq!(names("mail"), ["Mail", "Address"]);
    assert_eq!(names(";BYE"), ["Sign off"]);
    assert_eq!(names(""), ["Address", "Mail", "Sign off"]);
}

#[test]
fn a_keyword_expands_at_its_last_letter_where_a_word_starts() {
    let watched = watched(&[";sig", "brb", ";s"], When::AtOnce);
    assert_eq!(typed(&watched, "hi brb"), found("brb", None));
    assert_eq!(typed(&watched, "(brb"), found("brb", None));
    assert_eq!(typed(&watched, "xbrb"), None);
    assert_eq!(typed(&watched, "a;s"), None);
    assert_eq!(typed(&watched, "BRB"), None);
}

#[test]
fn after_a_delimiter_the_longer_keyword_can_win() {
    let watched = watched(&[";s", ";sig"], When::AfterDelimiter);
    assert_eq!(typed(&watched, ";sig"), None);
    assert_eq!(typed(&watched, ";sig "), found(";sig", Some(' ')));
    assert_eq!(typed(&watched, ";s,"), found(";s", Some(',')));
    assert_eq!(typed(&watched, ";sigh "), None);
    assert_eq!(
        found(";s", Some(',')).map(|found| found.typed()),
        Some(";s,".into())
    );
}

#[test]
fn a_correction_counts_and_a_moved_caret_starts_over() {
    let watched = watched(&[";sig"], When::AtOnce);
    let mut typed = Typed::default();
    let mut press = |keys: &[Key]| (keys.iter()).fold(None, |_, key| typed.key(*key, &watched));
    let c = Key::Char;
    assert_eq!(
        press(&[c(';'), c('s'), c('o'), Key::Backspace, c('i'), c('g')]),
        found(";sig", None)
    );
    assert_eq!(press(&[c('g')]), None);
    assert_eq!(press(&[c(';'), c('s'), Key::Other, c('i'), c('g')]), None);
}

#[test]
fn a_word_longer_than_any_keyword_is_still_a_word() {
    let watched = watched(&["brb"], When::AtOnce);
    assert_eq!(typed(&watched, "abcdefghijklmnopbrb"), None);
}

#[test]
fn text_that_grew_by_a_letter_was_typed() {
    assert!(grown("", "a"));
    assert!(grown("hello ;si", "hello ;sig"));
    assert!(!grown("hello ;sig", "hello ;sig"));
    assert!(!grown("hello", "hello ;sig"));
    assert!(!grown("hello ;sigh", "hello ;sig"));
    let long = "é".repeat(100);
    assert!(grown(&long, &format!("{}x", &long[20..])));
}

#[test]
fn keys_typed_before_the_snippet_lands_are_kept() {
    let put = |delete: usize, text: &str| Some((delete, text.to_owned()));
    assert_eq!(caught_up("on ;d", ";d", "22 é", 0), put(2, "22 é"));
    assert_eq!(caught_up("on ;d so", ";d", "22 é", 0), put(5, "22 é so"));
    assert_eq!(caught_up(";d so", ";d", "[é]", 1), put(5, "[é so]"));
    assert_eq!(caught_up("gone", ";d", "22", 0), None);
}

fn filled(text: &str) -> Filled {
    let now: Zoned = "2026-12-22T15:04:09+00:00[Europe/London]".parse().unwrap();
    fill(
        text,
        &Sources {
            now: &now,
            hour_24: false,
            clipboard: &|back| ["copied", "older "].get(back).map(|&text| text.into()),
            snippet: &|name| match name {
                "sig" => Some("Me, {day}".into()),
                "loop" => Some("{snippet name=\"loop\"}".into()),
                _ => None,
            },
            argument: &|name| (name == "who").then(|| "Ada".into()),
            uuid: &|| "0-0".into(),
        },
    )
}

#[test]
fn placeholders_are_filled() {
    for (text, expected) in [
        ("plain", "plain"),
        ("{clipboard}", "copied"),
        ("{clipboard offset=1 | trim | uppercase}!", "OLDER!"),
        ("{clipboard offset=9}", ""),
        ("{date}", "22 Dec 2026"),
        ("{time}", "3:04 PM"),
        ("{datetime}", "22 Dec 2026 at 3:04 PM"),
        ("{day offset=-3d}", "Saturday"),
        (
            "{date offset=\"+1y -1M\" format=\"yyyy-MM-dd\"}",
            "2027-11-22",
        ),
        ("{time offset=+30m format=\"HH:mm:ss\"}", "15:34:09"),
        (
            "{date format=\"EEE d MMMM yy, 'week' w ''Q''\"}",
            "Tue 22 December 26, week 52 '4'",
        ),
        (
            "{date format=\"yyyy-MM-dd'T'HH:mm:ssXXX\"}",
            "2026-12-22T15:04:09Z",
        ),
        ("{uuid}", "0-0"),
        ("Hi {argument name=\"who\"}", "Hi Ada"),
        ("{argument name=\"mood\" default=\"fine\"}", "fine"),
        ("-- {snippet name=\"sig\"}", "-- Me, Tuesday"),
        ("{clipboard | json-stringify}", "\"copied\""),
        ("{clipboard offset=1 | percent-encode}", "older%20"),
    ] {
        assert_eq!(filled(text).text, expected, "{text}");
    }
}

#[test]
fn braces_that_are_no_placeholder_stay() {
    for text in [
        "fn main() { println!(\"{date\") }",
        "{unknown}",
        "{date offset=soon}",
        "{date | sideways}",
        "{snippet name=\"nobody\"}",
        "{snippet name=\"loop\"}",
        "{}",
        "{",
    ] {
        assert_eq!(filled(text).text, text);
    }
    assert_eq!(filled("{{date}}").text, "{22 Dec 2026}");
}

#[test]
fn the_caret_lands_at_the_first_cursor() {
    let filled = filled("<b>{cursor}</b>{cursor}");
    assert_eq!(filled.text, "<b></b>");
    assert_eq!(filled.cursor, Some(3));
}

#[test]
fn each_argument_is_asked_for_once() {
    let ask = "{argument name=\"tone\" options=\"happy, sad\"} {argument} \
        {argument name=\"tone\" default=\"sad\"} {snippet name=\"other\"}";
    let other = |name: &str| (name == "other").then(|| "{argument name=\"inner\"}".to_owned());
    let asked = arguments(ask, &other);
    let names: Vec<&str> = asked.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["tone", "Argument", "inner"]);
    assert_eq!(asked[0].options, ["happy", "sad"]);
    assert_eq!(asked[0].default.as_deref(), Some("sad"));
}

#[test]
fn every_placeholder_the_editor_offers_is_one() {
    for (_, tag) in OFFERED {
        let found = spans(&format!("é {tag}!"));
        assert_eq!(found, vec![3..3 + tag.len()], "{tag}");
    }
}
