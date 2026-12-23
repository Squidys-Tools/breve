//! The Checksum kit: no card, a line in a file's right-click menu on the ledge and in the
//! stash. It reads the files on a thread of its own and copies their SHA-256: one file's alone,
//! or several as `sha256sum` writes them, a line each with the name after.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use gpui::{App, ClipboardItem, ClipboardKind, Context};

use super::{Effect, Kit, LedgeAction};
use crate::log::LogErr;
use crate::transform::fetch::hash;
use crate::{Island, log};
use model::download::hex;
use model::ledge::{Item, Kind};

#[derive(Default)]
pub struct State;

impl Kit for State {
    /// Files only: a folder has no single checksum.
    fn ledge_actions(&self, items: &[Item]) -> Vec<LedgeAction> {
        if items.is_empty() || items.iter().any(|item| item.kind != Kind::File) {
            return Vec::new();
        }
        vec![LedgeAction {
            label: "Copy SHA-&256",
            action: 1,
        }]
    }

    fn ledge_chosen(
        &mut self,
        _action: u8,
        paths: Vec<PathBuf>,
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        let (sender, receiver) = async_channel::bounded(1);
        let spawned = std::thread::Builder::new()
            .name("breve-checksum".into())
            .spawn(move || {
                sender.send_blocking(sums(&paths)).log_err();
            });
        if let Err(err) = spawned {
            eprintln!("breve: no checksum thread: {err}");
            return None;
        }
        cx.spawn(async move |_, cx| match receiver.recv().await {
            Ok(Ok(sums)) => {
                log("checksum copied");
                let copy = |cx: &mut App| {
                    cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(sums))
                };
                cx.update(copy);
            }
            Ok(Err(err)) => log(&format!("checksum failed: {err}")),
            Err(_) => log("checksum thread ended without a word"),
        })
        .detach();
        None
    }
}

/// One file's SHA-256 in hex, or a `sha256sum` line for each of several.
fn sums(paths: &[PathBuf]) -> std::io::Result<String> {
    let never = AtomicBool::new(false);
    let mut lines = Vec::new();
    for path in paths {
        let digest = hex(&hash(path, &never)?);
        lines.push(match paths {
            [_] => digest,
            _ => format!("{digest}  {}", name(path)),
        });
    }
    Ok(lines.join("\r\n"))
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn one_file_is_its_digest_and_several_are_sha256sum_lines() {
        let dir = std::env::temp_dir().join(format!("breve-checksum-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (abc, empty) = (dir.join("abc.txt"), dir.join("empty"));
        std::fs::write(&abc, "abc").unwrap();
        std::fs::write(&empty, "").unwrap();

        assert_eq!(sums(std::slice::from_ref(&abc)).unwrap(), ABC);
        assert_eq!(
            sums(&[abc, empty]).unwrap(),
            format!("{ABC}  abc.txt\r\n{EMPTY}  empty")
        );
        assert!(sums(&[dir.join("gone")]).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
