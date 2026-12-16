//! LiteLLM's price table, fetched on the reading thread at most once a day and only while the
//! Kits page shows, then kept in `breve/ai-stats` in the user's data folder, so a new model is
//! priced without a release of breve. Offline, the last copy stands, or Claude's built-in prices.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::config;
use crate::log::LogErr;
use crate::os::http::{self, Response};
use model::ai_stats::Prices;

const HOST: &str = "raw.githubusercontent.com";
const PATH: &str = "/BerriAI/litellm/main/model_prices_and_context_window.json";
/// The whole table is about 6 MB; room for it to grow.
const LIMIT: usize = 32 << 20;
const STALE: Duration = Duration::from_secs(24 * 3600);
/// After a failed fetch, the next waits this long.
const RETRY: Duration = Duration::from_secs(3600);

#[derive(Default)]
pub(super) struct Pricing {
    prices: Prices,
    /// When the prices held were fetched; None before any were.
    fetched: Option<SystemTime>,
    read_kept: bool,
    tried: Option<Instant>,
}

impl Pricing {
    /// The prices to use now, fetched again first when a day old. Blocks: call it off the UI
    /// thread.
    pub(super) fn current(&mut self) -> &Prices {
        if !self.read_kept {
            self.read_kept = true;
            self.read();
        }
        let stale = self
            .fetched
            .is_none_or(|at| at.elapsed().is_ok_and(|age| age >= STALE));
        if stale && self.tried.is_none_or(|at| at.elapsed() >= RETRY) {
            self.tried = Some(Instant::now());
            self.fetch();
        }
        &self.prices
    }

    fn read(&mut self) {
        let Some(file) = file() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&file) else {
            return;
        };
        let Some(prices) = serde_json::from_str::<Prices>(&text).log_err() else {
            return;
        };
        self.prices = prices;
        self.fetched = std::fs::metadata(&file)
            .and_then(|meta| meta.modified())
            .log_err();
    }

    fn fetch(&mut self) {
        let Response::Body(body) = http::get(HOST, PATH, LIMIT) else {
            eprintln!("breve: could not fetch LiteLLM's prices");
            return;
        };
        let Some(prices) = std::str::from_utf8(&body)
            .ok()
            .and_then(Prices::from_litellm)
        else {
            eprintln!("breve: LiteLLM's prices did not read as its table");
            return;
        };
        self.prices = prices;
        self.fetched = Some(SystemTime::now());
        if let Some(file) = file() {
            keep(&file, &self.prices).log_err();
        }
    }
}

/// Through a temp file renamed over the real one, so a kill never leaves half the table.
fn keep(file: &Path, prices: &Prices) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_string(prices)?)?;
    std::fs::rename(&tmp, file)
}

/// A run with `BREVE_STATE` set is scripted and keeps nothing on disk.
fn file() -> Option<PathBuf> {
    if config::get().state.is_some() {
        return None;
    }
    let home = crate::os::data_home(|name| std::env::var_os(name))?;
    Some(home.join("breve").join("ai-stats").join("prices.json"))
}
