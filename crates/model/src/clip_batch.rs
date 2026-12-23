//! Pasting several copies in a row: which of them go onto the clipboard together, so there are
//! as few pastes as can be. Texts join, a line each, files go as one list, an image goes alone.

use std::path::PathBuf;

use super::clipboard::{Content, Entry};

/// What one paste puts on the clipboard.
#[derive(Debug, PartialEq, Eq)]
pub enum Batch {
    Text(String),
    Files(Vec<PathBuf>),
    /// The image of the entry with this id.
    Image(u64),
}

/// The pastes `entries` take, in their order; `newline` parts one text from the next, unless the
/// one before already ends its line.
pub fn batches<'a>(entries: impl IntoIterator<Item = &'a Entry>, newline: &str) -> Vec<Batch> {
    let mut batches: Vec<Batch> = Vec::new();
    for entry in entries {
        match (&entry.content, batches.last_mut()) {
            (Content::Text(text), Some(Batch::Text(before))) => {
                if !before.ends_with('\n') {
                    before.push_str(newline);
                }
                before.push_str(text);
            }
            (Content::Files(files), Some(Batch::Files(before))) => {
                before.extend_from_slice(files);
            }
            (Content::Text(text), _) => batches.push(Batch::Text(text.clone())),
            (Content::Files(files), _) => batches.push(Batch::Files(files.clone())),
            (Content::Image { .. }, _) => batches.push(Batch::Image(entry.id)),
        }
    }
    batches
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, content: Content) -> Entry {
        Entry {
            id,
            content,
            app: None,
            copied: 0,
            pinned: false,
            image_text: None,
        }
    }

    #[test]
    fn neighbours_of_a_kind_go_in_one_paste_in_the_order_chosen() {
        let text = |s: &str| Content::Text(s.into());
        let file = |s: &str| Content::Files(vec![s.into()]);
        let image = Content::Image {
            width: 1,
            height: 1,
            hash: 0,
        };
        let entries = [
            entry(1, text("one")),
            entry(2, text("two\n")),
            entry(3, text("three")),
            entry(4, image.clone()),
            entry(5, image),
            entry(6, file("a")),
            entry(7, file("b")),
            entry(8, text("four")),
        ];
        assert_eq!(
            batches(&entries, "\n"),
            [
                Batch::Text("one\ntwo\nthree".into()),
                Batch::Image(4),
                Batch::Image(5),
                Batch::Files(vec!["a".into(), "b".into()]),
                Batch::Text("four".into()),
            ]
        );
    }
}
