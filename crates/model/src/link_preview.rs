//! A copied link's preview: whether its page may be fetched at all, and what the page says about
//! itself (its Open Graph tags, else its title). Fetching a link someone copied is riskier than
//! asking a site for its icon: some links act when opened (a one-time sign-in, a password
//! reset). So only a public https name is asked (see `favicon`), and never a link with a user
//! name, a token-like path segment, or a query that looks like it carries a credential.

use super::favicon::{attribute, icon_host, tags};

/// A path segment this long is a name; longer, or shorter with letters and digits mixed in a
/// way words aren't, it may be a key.
const TOKEN: usize = 20;
const LONG_TOKEN: usize = 32;
/// A description longer than this is cut; the preview shows a couple of lines.
const DESCRIPTION: usize = 300;
/// Query keys that usually carry a credential; names ending in token, secret, key or password
/// are caught without listing each one.
const SENSITIVE_KEYS: &[&str] = &[
    "assertion",
    "auth",
    "authcode",
    "authorization",
    "code",
    "credential",
    "credentials",
    "jwt",
    "nonce",
    "oauth",
    "passwd",
    "pwd",
    "session",
    "sessionid",
    "sid",
    "sig",
    "signature",
    "sso",
    "state",
    "ticket",
];
/// A nested link carrying one of these in its query is as risky as carrying it directly.
const SENSITIVE_ASSIGNMENTS: &[&str] = &[
    "token=",
    "secret=",
    "code=",
    "session=",
    "sessionid=",
    "sig=",
    "signature=",
    "jwt=",
    "password=",
];

/// What a page says about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    pub title: Option<String>,
    pub description: Option<String>,
    /// Where its picture is, as written: resolve it against the page's host.
    pub image: Option<String>,
}

/// The host and path to fetch for `link`'s preview, or `None` when it must not be fetched.
pub fn fetchable(link: &str) -> Option<(String, String)> {
    let t = link.trim();
    let rest = ["https://", "http://"]
        .iter()
        .find_map(|scheme| {
            t.get(..scheme.len())
                .filter(|s| s.eq_ignore_ascii_case(scheme))
                .map(|s| &t[s.len()..])
        })
        .unwrap_or(t);
    let rest = rest.split('#').next().unwrap_or(rest);
    let split = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(split);
    if authority.contains('@') {
        return None;
    }
    let host = icon_host(authority)?;
    let path = if tail.is_empty() {
        "/".to_string()
    } else if tail.starts_with('/') {
        tail.to_string()
    } else {
        format!("/{tail}")
    };
    let (base, query) = match path.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (path.as_str(), None),
    };
    let secret = base
        .split('/')
        .any(|segment| token_like(segment) || token_like(&decoded(segment)));
    let safe = query.is_none_or(query_safe);
    if secret || !safe {
        return None;
    }
    Some((host, path))
}

/// Whether `text` is shaped like a key rather than a word: long and dense, or long enough with
/// letters and digits mixed the way words aren't.
fn token_like(text: &str) -> bool {
    let letters = text.bytes().any(|b| b.is_ascii_alphabetic());
    let digits = text.bytes().filter(u8::is_ascii_digit).count();
    let dense = text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+' | b'/' | b'='));
    dense && (text.len() >= LONG_TOKEN || (text.len() >= TOKEN && letters && digits >= 3))
}

/// Whether every parameter in `query` reads as an ordinary content selector rather than a
/// credential. Percent-decoded for the check; the fetched path keeps its encoding.
fn query_safe(query: &str) -> bool {
    query.split('&').all(|part| {
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        let key = form_decoded(key).to_ascii_lowercase();
        let value = form_decoded(value);
        let nested = value.to_ascii_lowercase();
        let embedded = SENSITIVE_ASSIGNMENTS
            .iter()
            .any(|needle| nested.contains(needle));
        !sensitive_key(&key) && !token_like(&key) && !token_like(&value) && !embedded
    })
}

fn sensitive_key(key: &str) -> bool {
    let compact: String = key.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    SENSITIVE_KEYS.contains(&compact.as_str())
        || compact.ends_with("token")
        || compact.ends_with("secret")
        || compact.ends_with("key")
        || compact.ends_with("password")
}

/// Percent-decode a query key or value; in a query, `+` is a space. Invalid encoding is kept.
fn form_decoded(text: &str) -> String {
    decoding(text, true)
}

/// Percent-decode what a link carrying meaning can hide behind. Invalid encoding is kept as written.
fn decoded(text: &str) -> String {
    decoding(text, false)
}

fn decoding(text: &str, plus_space: bool) -> String {
    let hex = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    };
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' if plus_space => out.push(b' '),
            b'%' if at + 2 < bytes.len() => match (hex(bytes[at + 1]), hex(bytes[at + 2])) {
                (Some(high), Some(low)) => {
                    out.push(high * 16 + low);
                    at += 2;
                }
                _ => out.push(b'%'),
            },
            byte => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What `html` says about itself: `og:` tags first, then `twitter:` ones, then its `<title>`.
pub fn page_preview(html: &str) -> Preview {
    let lower = html.to_ascii_lowercase();
    let meta = |names: [&str; 2]| {
        let mut found: [Option<String>; 2] = [None, None];
        for tag in tags(html, &lower, "<meta") {
            let key = attribute(tag, "property").or_else(|| attribute(tag, "name"));
            let (Some(key), Some(content)) = (key, attribute(tag, "content")) else {
                continue;
            };
            let key = key.to_ascii_lowercase();
            if let Some(slot) = names.iter().position(|name| key == *name)
                && found[slot].is_none()
            {
                found[slot] = Some(tidy(content)).filter(|c| !c.is_empty());
            }
        }
        let [first, second] = found;
        first.or(second)
    };
    let title = meta(["og:title", "twitter:title"]).or_else(|| {
        let start = lower.find("<title")?;
        let open = start + lower[start..].find('>')? + 1;
        let close = open + lower[open..].find("</title")?;
        Some(tidy(&html[open..close])).filter(|t| !t.is_empty())
    });
    let description = meta(["og:description", "twitter:description"])
        .map(|d| d.chars().take(DESCRIPTION).collect());
    let image = meta(["og:image", "twitter:image"]);
    Preview {
        title,
        description,
        image,
    }
}

/// Entities decoded and runs of whitespace made one space.
fn tidy(text: &str) -> String {
    let decoded = text
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::favicon::page_icon;

    #[test]
    fn only_safe_public_links_are_fetched() {
        let to = |h: &str, p: &str| Some((h.to_string(), p.to_string()));
        assert_eq!(
            fetchable("https://github.com/zed-industries/zed"),
            to("github.com", "/zed-industries/zed")
        );
        assert_eq!(fetchable(" www.example.com "), to("www.example.com", "/"));
        assert_eq!(
            fetchable("https://en.wikipedia.org/wiki/Rust_(programming_language)#History"),
            to("en.wikipedia.org", "/wiki/Rust_(programming_language)")
        );
        assert_eq!(
            fetchable("https://example.com/2026/11/the-long-read-about-something"),
            to("example.com", "/2026/11/the-long-read-about-something")
        );
        assert_eq!(
            fetchable("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            to("www.youtube.com", "/watch?v=dQw4w9WgXcQ")
        );
        assert_eq!(
            fetchable("https://example.com?page=2"),
            to("example.com", "/?page=2")
        );
        assert_eq!(
            fetchable("https://example.com/search?q=rust+link+preview+in+a+long+question&page=2"),
            to(
                "example.com",
                "/search?q=rust+link+preview+in+a+long+question&page=2"
            )
        );
        for refused in [
            "https://example.com/reset?token=abc",
            "https://example.com/login?code=abc",
            "https://example.com/x?api_key=abc",
            "https://example.com/x?%74oken=abc",
            "https://example.com/x?v=0123456789abcdef0123456789abcdef",
            "https://example.com/x?next=https%3A%2F%2Fexample.com%2Freset%3Ftoken%3Dabc",
            "https://user:pass@example.com/",
            "https://example.com/invite/a8F3kq92LmZx7Pq0Rt5Y",
            "https://example.com/invite/a8F3kq92LmZx7Pq0Rt5%59",
            "https://example.com/s/0123456789abcdef0123456789abcdef",
            "http://localhost:3000/x",
            "https://192.168.1.4/admin",
            "https://nas.local/share",
        ] {
            assert_eq!(fetchable(refused), None, "{refused}");
        }
    }

    #[test]
    fn an_unclosed_tag_swallows_the_ones_after_it() {
        let page = "<meta ".repeat(100_000) + r#"property="og:title" content="x"><title>y</title>"#;
        assert_eq!(page_preview(&page).title.as_deref(), Some("x"));
        assert_eq!(page_icon(&"<link ".repeat(100_000)), None);
    }

    #[test]
    fn a_page_describes_itself_with_its_best_tags() {
        let page = r#"<html><head><title>Fallback</title>
            <meta name="twitter:title" content="Tweet title">
            <meta property="og:title" content="Zed &amp; friends">
            <META PROPERTY="og:description" CONTENT="  Code at the   speed of thought ">
            <meta name="twitter:image" content="https://x.com/t.png">
            <meta property="og:image" content="/og.png"></head>"#;
        assert_eq!(
            page_preview(page),
            Preview {
                title: Some("Zed & friends".into()),
                description: Some("Code at the speed of thought".into()),
                image: Some("/og.png".into()),
            }
        );
        let bare = "<title>\n  Just a  title </title><meta name='twitter:image' content=t.png>";
        assert_eq!(
            page_preview(bare),
            Preview {
                title: Some("Just a title".into()),
                description: None,
                image: Some("t.png".into()),
            }
        );
        assert_eq!(page_preview("<p>nothing</p>"), Preview::default());
        let long = format!(
            r#"<meta property="og:description" content="{}">"#,
            "x".repeat(900)
        );
        assert_eq!(
            page_preview(&long).description.map(|d| d.len()),
            Some(DESCRIPTION)
        );
    }
}
