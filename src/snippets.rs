//! Snippets: the library kept in `snippets.json`, and what happens when one's keyword is typed in
//! an app (`os::typing`). The launcher's pages search and edit it (`launcher::snippets`); the
//! rules are in `model::snippets`.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use gpui::{App, Context, PathPromptOptions};

use crate::autostart::RegString;
use crate::launcher::palette::{self, Turn};
use crate::log::{LogErr, log};
use crate::os::{self, paste};
use crate::{Island, config};
use model::clipboard::Content;
use model::snippets::expand::{Match, Watched, When};
use model::snippets::placeholder::{self, Argument, Filled, Sources};
use model::snippets::{Id, Imported, Library, Problem, Snippet, parse};

const ENABLED: RegString<'static> = RegString::new(r"Software\breve", "Snippets");
const WHEN: RegString<'static> = RegString::new(r"Software\breve", "SnippetsExpand");
const AFTER_DELIMITER: &str = "after-delimiter";

static LIBRARY: OnceLock<Mutex<Library>> = OnceLock::new();
/// Keywords whose snippets ask for something first, on their way to the launcher.
static ASKING: Mutex<Option<async_channel::Sender<Asking>>> = Mutex::new(None);

struct Asking {
    id: Id,
    delimiter: Option<char>,
    /// The window it was typed in.
    previous: usize,
}

/// Whether keywords expand (`Snippets` = `off`: only the launcher has them).
pub(crate) fn is_enabled() -> bool {
    ENABLED.value().as_deref() != Some("off")
}

pub(crate) fn set_enabled(on: bool) -> os::Result<()> {
    if on {
        ENABLED.remove()?;
    } else {
        ENABLED.set("off")?;
    }
    watch();
    Ok(())
}

pub(crate) fn when() -> When {
    match WHEN.value().as_deref() {
        Some(AFTER_DELIMITER) => When::AfterDelimiter,
        _ => When::AtOnce,
    }
}

pub(crate) fn set_when(when: When) -> os::Result<()> {
    match when {
        When::AtOnce => WHEN.remove()?,
        When::AfterDelimiter => WHEN.set(AFTER_DELIMITER)?,
    }
    watch();
    Ok(())
}

/// The snippets, to read. Not to be held while anything else here is called.
pub(crate) fn library() -> MutexGuard<'static, Library> {
    let library = LIBRARY.get_or_init(|| Mutex::new(load(config::get().snippets.as_deref())));
    library.lock().unwrap_or_else(|err| err.into_inner())
}

/// Look out for the keywords from now on, and answer those whose snippets ask for something.
pub(crate) fn start(cx: &mut App) {
    let (sender, asked) = async_channel::unbounded();
    *ASKING.lock().unwrap_or_else(|err| err.into_inner()) = Some(sender);
    cx.spawn(async move |cx| {
        while let Ok(Asking {
            id,
            delimiter,
            previous,
        }) = asked.recv().await
        {
            cx.update(|cx| palette::turn_to(cx, previous, Turn::Ask(id, delimiter)));
        }
    })
    .detach();
    watch();
}

fn watch() {
    let keywords = match is_enabled() {
        true => library().keywords(),
        false => Vec::new(),
    };
    log(&format!("snippets watching {} keywords", keywords.len()));
    os::typing::watch(Watched::new(keywords, when()), expand);
}

/// A keyword was typed: put its snippet in its place, or ask for what it needs first. On a
/// thread of its own.
fn expand(found: Match) {
    let Some((id, snippet)) =
        (library().by_keyword(&found.keyword)).map(|(id, snippet)| (id, snippet.clone()))
    else {
        return;
    };
    log(&format!("snippet {id} typed"));
    if arguments(&snippet.text).is_empty() {
        let (text, back) = ready(&snippet.text, &[], found.delimiter);
        if !os::typing::replace(&found.typed(), &text, back) {
            log("snippet not put in");
        }
        return;
    }
    let previous = os::foreground_window().0 as usize;
    if !os::typing::replace(&found.typed(), "", 0) {
        return log("snippet not asked for: its keyword stays");
    }
    let asking = ASKING.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(sender) = asking.as_ref() {
        let asked = Asking {
            id,
            delimiter: found.delimiter,
            previous,
        };
        sender.try_send(asked).log_err();
    }
}

/// What `text` asks for before it can be put in.
pub(crate) fn arguments(text: &str) -> Vec<Argument> {
    placeholder::arguments(text, &named)
}

fn named(name: &str) -> Option<String> {
    library().named(name).map(|snippet| snippet.text.clone())
}

/// `text` filled in now, with `given` for its arguments by name and `after` behind it, and how
/// many characters back from its end the caret goes. Reads the clipboard: not on the UI thread.
pub(crate) fn ready(
    text: &str,
    given: &[(String, String)],
    after: Option<char>,
) -> (String, usize) {
    let Filled { mut text, cursor } = fill(text, given);
    text.extend(after);
    let back = cursor.map_or(0, |cursor| back(&text[cursor..]));
    (text, back)
}

/// How many times Left is pressed to go back over `text`.
fn back(text: &str) -> usize {
    use unicode_segmentation::UnicodeSegmentation;
    text.graphemes(true).count()
}

fn fill(text: &str, given: &[(String, String)]) -> Filled {
    placeholder::fill(
        text,
        &Sources {
            now: &jiff::Zoned::now(),
            hour_24: crate::launcher::hour_24(),
            clipboard: &copied,
            snippet: &named,
            argument: &|name| {
                (given.iter()).find_map(|(known, value)| (known == name).then(|| value.clone()))
            },
            uuid: &|| uuid::Uuid::new_v4().to_string(),
        },
    )
}

/// The text copied `back` copies ago. Those before the last come from clipboard history.
fn copied(back: usize) -> Option<String> {
    if back == 0 {
        return os::clipboard::current_text();
    }
    let entries = crate::clipboard::entries();
    let mut texts = entries.iter().filter_map(|entry| match &entry.content {
        Content::Text(text) => Some(text.clone()),
        Content::Files(_) | Content::Image { .. } => None,
    });
    texts.nth(back)
}

pub(crate) fn save(snippet: Snippet, id: Option<Id>) -> Result<Id, Problem> {
    change(|library| library.save(snippet, id))
}

pub(crate) fn duplicate(id: Id) -> Option<Id> {
    change(|library| library.duplicate(id))
}

pub(crate) fn remove(id: Id) {
    change(|library| library.remove(id));
}

/// Change the library, keep it, and look out for the keywords it has now.
fn change<T>(change: impl FnOnce(&mut Library) -> T) -> T {
    let (done, json) = {
        let mut library = library();
        let done = change(&mut library);
        (done, library.to_json())
    };
    if let Some(file) = &config::get().snippets
        && let Err(err) = write(file, &json)
    {
        eprintln!("breve: could not save the snippets: {err}");
    }
    watch();
    done
}

fn load(file: Option<&Path>) -> Library {
    let Some(file) = file else {
        return Library::default();
    };
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Library::default(),
        Err(err) => {
            eprintln!("breve: could not read {}: {err}", file.display());
            String::new()
        }
    };
    if let Some(snippets) = parse(&text) {
        return Library::new(snippets);
    }
    // They were written by hand: put aside, not written over by the next save.
    let aside = file.with_extension("unreadable.json");
    eprintln!(
        "breve: no snippets in {}, now {}",
        file.display(),
        aside.display()
    );
    std::fs::rename(file, aside).log_err();
    Library::default()
}

/// Through a temp file renamed over the real one, so a kill never leaves half of it.
fn write(file: &Path, json: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, file)
}

/// Ask for a file of snippets, breve's or Raycast's, add those in it, and show them in the
/// launcher with what came of it.
pub(crate) fn import(previous: usize, cx: &mut Context<Island>) {
    let answer = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Import snippets".into()),
    });
    cx.spawn(async move |_, cx| {
        let Some(file) = (answer.await.log_err())
            .and_then(|answer| answer.log_err())
            .flatten()
            .and_then(|files| files.into_iter().next())
        else {
            return;
        };
        let read = std::fs::read_to_string(&file).log_err();
        let said = match read.as_deref().and_then(parse) {
            Some(snippets) => imported(change(|library| library.import(snippets))),
            None => "No snippets in that file".to_owned(),
        };
        cx.update(|cx| palette::turn_to(cx, previous, Turn::Snippets(Some(said))));
    })
    .detach();
}

fn imported(done: Imported) -> String {
    let mut said = match done.added {
        1 => "Imported 1 snippet".to_owned(),
        added => format!("Imported {added} snippets"),
    };
    if done.known > 0 {
        said += &format!(", {} already here", done.known);
    }
    if done.without_keyword > 0 {
        said += &format!(", {} without its keyword", done.without_keyword);
    }
    said
}

/// Ask where to, and write every snippet there in the file Raycast imports too.
pub(crate) fn export(previous: usize, cx: &mut Context<Island>) {
    let folder = os::folder::downloads().unwrap_or_else(|| PathBuf::from("."));
    let answer = cx.prompt_for_new_path(&folder, Some("snippets.json"));
    cx.spawn(async move |_, cx| {
        let Some(file) = (answer.await.log_err())
            .and_then(|answer| answer.log_err())
            .flatten()
        else {
            return;
        };
        let (json, count) = {
            let library = library();
            (library.to_json(), library.len())
        };
        let said = match write(&file, &json) {
            Ok(()) => format!("Exported {count} snippets"),
            Err(err) => format!("Not exported: {err}"),
        };
        cx.update(|cx| palette::turn_to(cx, previous, Turn::Snippets(Some(said))));
    })
    .detach();
}

/// Fill `text` and put it into the window `previous`, which the launcher came from, or on the
/// clipboard if that takes no text. On a thread of its own: it waits on that app.
pub(crate) fn put(
    text: String,
    given: Vec<(String, String)>,
    after: Option<char>,
    previous: usize,
) {
    std::thread::Builder::new()
        .name("breve-snippet".into())
        .spawn(move || {
            let is_back = paste::bring_back(os::HWND(previous as *mut _));
            let (text, back) = ready(&text, &given, after);
            if !(is_back && os::typing::replace("", &text, back)) {
                log("snippet copied: the app in front did not take it");
                paste::put(&paste::Data::Text(text));
            }
        })
        .log_err();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_no_snippets_is_put_aside() {
        let folder = std::env::temp_dir().join(format!("breve-snippets-{}", std::process::id()));
        let file = folder.join("snippets.json");
        write(&file, "[{\"name\":\"a\",\"text\":\"b\"}]").unwrap();
        assert_eq!(load(Some(&file)).len(), 1);
        write(&file, "[{\"name\":").unwrap();
        assert!(load(Some(&file)).is_empty());
        assert!(!file.exists() && folder.join("snippets.unreadable.json").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_caret_goes_back_over_what_reads_as_characters() {
        let (text, back) = ready("<b>{cursor}é👩‍👧\n</b>", &[], Some(' '));
        assert_eq!(text, "<b>é👩‍👧\n</b> ");
        assert_eq!(back, 8);
    }
}
