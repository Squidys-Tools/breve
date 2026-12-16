//! What a model's tokens cost at list prices. Prices come from LiteLLM's public table
//! (`model_prices_and_context_window.json`), which T3 Code and ccusage price from too, kept to
//! Anthropic's and OpenAI's models; Claude's prices built in here stand in until it is fetched.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use super::Usage;

/// Dollars per token.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rates {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write_5m: f64,
    pub cache_write_1h: f64,
}

impl Rates {
    pub fn cost(self, usage: Usage) -> f64 {
        usage.input as f64 * self.input
            + usage.output as f64 * self.output
            + usage.cache_read as f64 * self.cache_read
            + usage.cache_write_5m as f64 * self.cache_write_5m
            + usage.cache_write_1h as f64 * self.cache_write_1h
    }

    /// What reading from the cache saved over sending the same tokens as fresh input.
    pub fn cache_savings(self, usage: Usage) -> f64 {
        usage.cache_read as f64 * (self.input - self.cache_read).max(0.0)
    }
}

/// Claude's prices in dollars per million tokens (input, output, cache read), for when
/// LiteLLM's table was never fetched. Cache writes are 1.25× input for five minutes and 2× for
/// an hour.
const BUILT_IN: [(&str, f64, f64, f64); 17] = [
    ("claude-fable-5-2", 8.0, 40.0, 0.20),
    ("claude-mythos-5-2", 8.0, 40.0, 0.20),
    ("claude-fable-5", 10.0, 50.0, 1.0),
    ("claude-mythos-5", 10.0, 50.0, 1.0),
    ("claude-opus-5-5", 4.0, 20.0, 0.20),
    ("claude-opus-5", 5.0, 25.0, 0.50),
    ("claude-opus-4-8", 5.0, 25.0, 0.50),
    ("claude-opus-4-7", 5.0, 25.0, 0.50),
    ("claude-opus-4-6", 5.0, 25.0, 0.50),
    ("claude-opus-4-5", 5.0, 25.0, 0.50),
    ("claude-opus-4", 15.0, 75.0, 1.50),
    ("claude-sonnet-5-5", 2.0, 10.0, 0.10),
    ("claude-sonnet-5", 2.0, 10.0, 0.20),
    ("claude-sonnet-4", 3.0, 15.0, 0.30),
    ("claude-haiku-5-5", 0.10, 0.50, 0.01),
    ("claude-haiku-4-5", 1.0, 5.0, 0.10),
    ("claude-3-5-haiku", 0.80, 4.0, 0.08),
];

/// The providers whose models the agents run, as LiteLLM names them.
const PROVIDERS: [&str; 2] = ["anthropic", "openai"];

/// A model's prices by its name, as fetched.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Prices {
    models: BTreeMap<String, Rates>,
}

#[derive(Deserialize)]
struct LiteLlm {
    litellm_provider: Option<String>,
    input_cost_per_token: Option<f64>,
    output_cost_per_token: Option<f64>,
    cache_read_input_token_cost: Option<f64>,
    cache_creation_input_token_cost: Option<f64>,
    cache_creation_input_token_cost_above_1hr: Option<f64>,
}

impl Prices {
    /// LiteLLM's table, Anthropic's and OpenAI's models under their bare names. None when it
    /// holds none of them, so a page that isn't the table never replaces a good one.
    pub fn from_litellm(json: &str) -> Option<Prices> {
        let table: HashMap<String, serde_json::Value> = serde_json::from_str(json).ok()?;
        let models: BTreeMap<String, Rates> = (table.into_iter())
            .filter(|(name, _)| !name.contains('/'))
            .filter_map(|(name, entry)| {
                let entry: LiteLlm = serde_json::from_value(entry).ok()?;
                let provider = entry.litellm_provider.as_deref()?;
                if !PROVIDERS.contains(&provider) {
                    return None;
                }
                let input = entry.input_cost_per_token?;
                let write = entry.cache_creation_input_token_cost.unwrap_or(input);
                Some((
                    name,
                    Rates {
                        input,
                        output: entry.output_cost_per_token?,
                        cache_read: entry.cache_read_input_token_cost.unwrap_or(input),
                        cache_write_5m: write,
                        cache_write_1h: entry
                            .cache_creation_input_token_cost_above_1hr
                            .unwrap_or(write),
                    },
                ))
            })
            .collect();
        (!models.is_empty()).then_some(Prices { models })
    }

    /// The prices for `model`: its own, else those of the longest name it extends (a dated
    /// release of a known model), else Claude's built in.
    pub fn rates(&self, model: &str) -> Option<Rates> {
        if let Some(rates) = self.models.get(model) {
            return Some(*rates);
        }
        let extended = (self.models.iter())
            .filter(|(name, _)| {
                model
                    .strip_prefix(name.as_str())
                    .is_some_and(|rest| rest.starts_with('-'))
            })
            .max_by_key(|(name, _)| name.len());
        if let Some((_, rates)) = extended {
            return Some(*rates);
        }
        let (_, input, output, read) = BUILT_IN
            .iter()
            .filter(|(prefix, ..)| model.starts_with(prefix))
            .max_by_key(|(prefix, ..)| prefix.len())?;
        let million = |price: f64| price / 1e6;
        Some(Rates {
            input: million(*input),
            output: million(*output),
            cache_read: million(*read),
            cache_write_5m: million(input * 1.25),
            cache_write_1h: million(input * 2.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MILLION: Usage = Usage {
        input: 1_000_000,
        output: 1_000_000,
        cache_write_5m: 0,
        cache_write_1h: 0,
        cache_read: 0,
    };

    fn dollars(prices: &Prices, model: &str, usage: Usage) -> Option<f64> {
        let cost = prices.rates(model)?.cost(usage);
        Some((cost * 1e6).round() / 1e6)
    }

    #[test]
    fn built_in_prices_follow_the_longest_matching_model() {
        let none = Prices::default();
        assert_eq!(dollars(&none, "claude-opus-5-5", MILLION), Some(24.0));
        assert_eq!(dollars(&none, "claude-opus-5", MILLION), Some(30.0));
        assert_eq!(
            dollars(&none, "claude-opus-4-1-20250805", MILLION),
            Some(90.0)
        );
        assert_eq!(dollars(&none, "gpt-6-luna", MILLION), None);
        let cached = Usage {
            cache_write_5m: 1_000_000,
            cache_write_1h: 1_000_000,
            cache_read: 1_000_000,
            ..Usage::default()
        };
        assert_eq!(
            dollars(&none, "claude-sonnet-5-5", cached),
            Some(2.5 + 4.0 + 0.1)
        );
    }

    #[test]
    fn litellm_prices_win_and_cover_openai() {
        let json = r#"{
            "sample_spec": {"input_cost_per_token": "0.0", "litellm_provider": "one of the providers"},
            "claude-opus-5-5": {"litellm_provider": "anthropic", "input_cost_per_token": 3e-06,
                "output_cost_per_token": 1.5e-05, "cache_read_input_token_cost": 3e-07,
                "cache_creation_input_token_cost": 3.75e-06,
                "cache_creation_input_token_cost_above_1hr": 6e-06},
            "gpt-5.2-codex": {"litellm_provider": "openai", "input_cost_per_token": 1.75e-06,
                "output_cost_per_token": 1.4e-05, "cache_read_input_token_cost": 1.75e-07},
            "anthropic/claude-opus-5-5": {"litellm_provider": "anthropic",
                "input_cost_per_token": 1.0, "output_cost_per_token": 1.0},
            "claude-opus-5-5-v1:0": {"litellm_provider": "bedrock",
                "input_cost_per_token": 1.0, "output_cost_per_token": 1.0}
        }"#;
        let prices = Prices::from_litellm(json).unwrap();
        assert_eq!(
            prices.models.len(),
            2,
            "other providers and prefixed names are left out"
        );
        assert_eq!(dollars(&prices, "claude-opus-5-5", MILLION), Some(18.0));
        assert_eq!(
            dollars(&prices, "claude-opus-5-5-20261201", MILLION),
            Some(18.0),
            "a dated release takes its model's prices"
        );
        assert_eq!(
            dollars(&prices, "claude-opus-5", MILLION),
            Some(30.0),
            "a model the table lacks falls back to the built-in prices"
        );
        let codex = Usage {
            input: 1_000_000,
            cache_read: 1_000_000,
            output: 1_000_000,
            ..Usage::default()
        };
        let rates = prices.rates("gpt-5.2-codex").unwrap();
        assert_eq!(
            dollars(&prices, "gpt-5.2-codex", codex),
            Some(1.75 + 0.175 + 14.0)
        );
        assert!((rates.cache_savings(codex) - 1.575).abs() < 1e-9);
        assert_eq!(
            rates.cache_write_1h, rates.input,
            "unpublished writes cost input"
        );
        let one_hour = Usage {
            cache_write_1h: 1_000_000,
            ..Usage::default()
        };
        assert_eq!(dollars(&prices, "claude-opus-5-5", one_hour), Some(6.0));
    }

    #[test]
    fn a_page_that_is_not_the_table_gives_nothing() {
        assert_eq!(Prices::from_litellm("<html>rate limited</html>"), None);
        assert_eq!(Prices::from_litellm("{}"), None);
    }

    #[test]
    fn kept_prices_read_back_the_same() {
        let json = r#"{"gpt-5": {"litellm_provider": "openai", "input_cost_per_token": 1.25e-06,
            "output_cost_per_token": 1e-05}}"#;
        let prices = Prices::from_litellm(json).unwrap();
        let kept = serde_json::to_string(&prices).unwrap();
        assert_eq!(serde_json::from_str::<Prices>(&kept).unwrap(), prices);
    }
}
