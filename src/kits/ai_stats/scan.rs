//! Reading the agents' transcripts: Claude Code's under `~/.claude/projects` and Codex's under
//! `~/.codex/sessions`, every `.jsonl` changed in the last month. Each file is read from where the
//! last scan stopped, so after the first scan only what was appended is read. The report is
//! priced at LiteLLM's prices (`prices`).

use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::prices::Pricing;
use model::ai_stats::{Ledger, Report, Tool, Transcript, WINDOW_DAYS};

/// What has been read, carried from one scan to the next.
pub struct Scanner {
    ledger: Ledger,
    files: HashMap<PathBuf, Read>,
    pricing: Pricing,
}

struct Read {
    /// Bytes read, up to the end of the last whole line.
    upto: u64,
    transcript: Transcript,
    session: u64,
}

impl Scanner {
    /// `offset`: the local time's offset from UTC, in seconds.
    pub fn new(offset: i64) -> Self {
        Scanner {
            ledger: Ledger::new(offset),
            files: HashMap::new(),
            pricing: Pricing::default(),
        }
    }

    /// Read what changed since the last scan, and the card's figures as of now.
    pub fn scan(&mut self) -> Report {
        let now = SystemTime::now();
        let since = now - Duration::from_secs(WINDOW_DAYS as u64 * 86_400);
        for (root, tool) in roots() {
            let mut found = Vec::new();
            transcripts(&root, since, &mut found);
            for (path, len) in found {
                self.read(path, len, tool);
            }
        }
        let unix = now
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        self.ledger.report(unix, self.pricing.current())
    }

    fn read(&mut self, path: PathBuf, len: u64, tool: Tool) {
        let read = self.files.entry(path.clone()).or_insert_with(|| Read {
            upto: 0,
            transcript: Transcript::new(tool),
            session: session(&path),
        });
        // A transcript is only appended to; a shorter one was rewritten, and its old lines were
        // counted already.
        if len < read.upto {
            read.upto = len;
        }
        if len == read.upto {
            return;
        }
        let Ok(mut file) = File::open(&path) else {
            return;
        };
        if file.seek(SeekFrom::Start(read.upto)).is_err() {
            return;
        }
        let mut reader = BufReader::with_capacity(1 << 20, file);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                // A line still being written waits for the next scan.
                Ok(0) | Err(_) => break,
                Ok(_) if line.last() != Some(&b'\n') => break,
                Ok(n) => {
                    read.upto += n as u64;
                    if let Ok(text) = std::str::from_utf8(&line) {
                        self.ledger.read(&mut read.transcript, read.session, text);
                    }
                }
            }
        }
    }
}

/// Where each agent keeps its transcripts, honouring their own settings for it.
fn roots() -> Vec<(PathBuf, Tool)> {
    let home = std::env::home_dir();
    let claude = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".claude")));
    let codex = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".codex")));
    let mut roots = Vec::new();
    if let Some(claude) = claude {
        roots.push((claude.join("projects"), Tool::Claude));
    }
    if let Some(codex) = codex {
        roots.push((codex.join("sessions"), Tool::Codex));
    }
    roots
}

/// Every `.jsonl` under `dir` changed since `since`, with its length.
fn transcripts(dir: &Path, since: SystemTime, found: &mut Vec<(PathBuf, u64)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            transcripts(&path, since, found);
        } else if kind.is_file()
            && path.extension().is_some_and(|ext| ext == "jsonl")
            && let Ok(meta) = entry.metadata()
            && meta.modified().is_ok_and(|at| at >= since)
        {
            found.push((path, meta.len()));
        }
    }
}

fn session(path: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}
