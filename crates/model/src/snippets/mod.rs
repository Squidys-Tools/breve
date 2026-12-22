//! Snippets, after Raycast's: saved text with a name, searched in the launcher, and typed out in
//! any app when its keyword is. The file they are kept in is Raycast's own export, a list of
//! `{name, text, keyword}`, so one moves to the other as it is.

pub mod date;
pub mod expand;
pub mod placeholder;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

/// Names a snippet while breve runs; the file has none.
pub type Id = u64;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub name: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
}

/// Why a snippet can't be saved as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    NoName,
    NoText,
    /// A keyword with a space, quote or backtick in it.
    BadKeyword,
    /// The snippet of this name has the keyword already.
    KeywordTaken(String),
}

impl Problem {
    pub fn message(&self) -> String {
        match self {
            Problem::NoName => "Give it a name".into(),
            Problem::NoText => "Type the text it stands for".into(),
            Problem::BadKeyword => "A keyword has no spaces, quotes or backticks".into(),
            Problem::KeywordTaken(name) => format!("\u{201c}{name}\u{201d} has this keyword"),
        }
    }
}

/// What an import did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub added: usize,
    /// Left out: the same name and text were there already.
    pub known: usize,
    /// Of those added, how many lost a keyword that was taken or can't be one.
    pub without_keyword: usize,
}

/// Every snippet, by name.
#[derive(Clone, Debug, Default)]
pub struct Library {
    snippets: Vec<(Id, Snippet)>,
    next: Id,
}

fn usable(keyword: &str) -> bool {
    !keyword.is_empty()
        && !(keyword.chars()).any(|c| c.is_whitespace() || c.is_control() || "`'\"".contains(c))
}

/// The snippets in a file breve or Raycast wrote; None if it is neither.
pub fn parse(json: &str) -> Option<Vec<Snippet>> {
    serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()
}

impl Library {
    pub fn new(snippets: Vec<Snippet>) -> Library {
        let mut library = Library::default();
        for snippet in snippets {
            library.insert(snippet);
        }
        library.sort();
        library
    }

    pub fn to_json(&self) -> String {
        let snippets: Vec<&Snippet> = self.snippets.iter().map(|(_, snippet)| snippet).collect();
        serde_json::to_string_pretty(&snippets).unwrap_or_else(|_| "[]".into())
    }

    pub fn len(&self) -> usize {
        self.snippets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.snippets.is_empty()
    }

    pub fn get(&self, id: Id) -> Option<&Snippet> {
        (self.snippets.iter()).find_map(|(at, snippet)| (*at == id).then_some(snippet))
    }

    pub fn named(&self, name: &str) -> Option<&Snippet> {
        let name = name.trim().to_lowercase();
        (self.snippets.iter())
            .map(|(_, snippet)| snippet)
            .find(|snippet| snippet.name.trim().to_lowercase() == name)
    }

    pub fn by_keyword(&self, keyword: &str) -> Option<(Id, &Snippet)> {
        (self.snippets.iter())
            .find(|(_, snippet)| snippet.keyword.as_deref() == Some(keyword))
            .map(|(id, snippet)| (*id, snippet))
    }

    pub fn keywords(&self) -> Vec<String> {
        (self.snippets.iter())
            .filter_map(|(_, snippet)| snippet.keyword.clone())
            .collect()
    }

    /// Why `snippet` can't be saved, as a new one or in place of `id`.
    pub fn problem(&self, snippet: &Snippet, id: Option<Id>) -> Option<Problem> {
        if snippet.name.trim().is_empty() {
            return Some(Problem::NoName);
        }
        if snippet.text.is_empty() {
            return Some(Problem::NoText);
        }
        let keyword = snippet.keyword.as_deref()?;
        if !usable(keyword) {
            return Some(Problem::BadKeyword);
        }
        (self.by_keyword(keyword))
            .filter(|(holder, _)| Some(*holder) != id)
            .map(|(_, holder)| Problem::KeywordTaken(holder.name.clone()))
    }

    /// Save `snippet` in place of `id`, or as a new one.
    pub fn save(&mut self, snippet: Snippet, id: Option<Id>) -> Result<Id, Problem> {
        if let Some(problem) = self.problem(&snippet, id) {
            return Err(problem);
        }
        let known = id.and_then(|id| self.snippets.iter_mut().find(|(at, _)| *at == id));
        let id = match known {
            Some((id, kept)) => {
                *kept = snippet;
                *id
            }
            None => self.insert(snippet),
        };
        self.sort();
        Ok(id)
    }

    /// Another of `id`, without its keyword, which only one can have.
    pub fn duplicate(&mut self, id: Id) -> Option<Id> {
        let kept = self.get(id)?;
        let copy = Snippet {
            name: format!("{} copy", kept.name),
            text: kept.text.clone(),
            keyword: None,
        };
        let id = self.insert(copy);
        self.sort();
        Some(id)
    }

    pub fn remove(&mut self, id: Id) {
        self.snippets.retain(|(at, _)| *at != id);
    }

    /// Add `snippets` to these. One already here is left alone, and one whose keyword is taken
    /// comes in without it, as Raycast does.
    pub fn import(&mut self, snippets: Vec<Snippet>) -> Imported {
        let mut done = Imported::default();
        for mut snippet in snippets {
            let known = (self.snippets.iter())
                .any(|(_, kept)| kept.name == snippet.name && kept.text == snippet.text);
            if known {
                done.known += 1;
                continue;
            }
            snippet.keyword = snippet.keyword.filter(|keyword| !keyword.is_empty());
            if let Some(keyword) = &snippet.keyword
                && (!usable(keyword) || self.by_keyword(keyword).is_some())
            {
                snippet.keyword = None;
                done.without_keyword += 1;
            }
            self.insert(snippet);
            done.added += 1;
        }
        self.sort();
        done
    }

    /// The snippets every word of `query` is in, by name; those it is in the name or keyword of
    /// come before those with it only in their text.
    pub fn matching(&self, query: &str) -> Vec<(Id, &Snippet)> {
        let query = query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let mut found: Vec<(bool, Id, &Snippet)> = (self.snippets.iter())
            .filter_map(|(id, snippet)| {
                let keyword = snippet.keyword.as_deref().unwrap_or_default();
                let title = format!("{} {keyword}", snippet.name).to_lowercase();
                let titled = words.iter().all(|word| title.contains(word));
                let text = || snippet.text.to_lowercase();
                let inside = titled || {
                    let text = text();
                    (words.iter()).all(|word| title.contains(word) || text.contains(word))
                };
                inside.then_some((!titled, *id, snippet))
            })
            .collect();
        found.sort_by_key(|(in_text, _, _)| *in_text);
        (found.into_iter())
            .map(|(_, id, snippet)| (id, snippet))
            .collect()
    }

    fn insert(&mut self, snippet: Snippet) -> Id {
        let id = self.next;
        self.next += 1;
        self.snippets.push((id, snippet));
        id
    }

    fn sort(&mut self) {
        (self.snippets).sort_by_cached_key(|(id, snippet)| (snippet.name.to_lowercase(), *id));
    }
}
