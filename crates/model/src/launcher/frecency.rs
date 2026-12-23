//! Launch ranks and recency, aged and bucketed for the launcher's ranking.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

const MAX_AGE: f64 = 10_000.0;
const HOUR_SECS: u64 = 60 * 60;
const DAY_SECS: u64 = 24 * HOUR_SECS;
const WEEK_SECS: u64 = 7 * DAY_SECS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Launch {
    rank: f64,
    last_used: u64,
}

/// Launch frecency as zoxide keeps it: ranks age toward a bounded total and multiply by recency buckets.
/// Bucket boundaries are exclusive: exactly an hour, day or week old uses the lower factor.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Frecency {
    entries: BTreeMap<String, Launch>,
}

impl Frecency {
    pub fn record(&mut self, id: &str, now: u64) {
        let launch = self.entries.entry(id.into()).or_default();
        launch.rank += 1.0;
        launch.last_used = now;
        self.age();
    }

    pub fn score(&self, id: &str, now: u64) -> f64 {
        self.entries.get(id).map_or(0.0, |launch| {
            let age = now.saturating_sub(launch.last_used);
            let recency = if age < HOUR_SECS {
                4.0
            } else if age < DAY_SECS {
                2.0
            } else if age < WEEK_SECS {
                0.5
            } else {
                0.25
            };
            launch.rank * recency
        })
    }

    /// The `limit` ids that score best now, best first; equal scores, the most recent first.
    pub fn top(&self, now: u64, limit: usize) -> Vec<String> {
        let mut ids: Vec<(&String, f64, u64)> = (self.entries.iter())
            .map(|(id, launch)| (id, self.score(id, now), launch.last_used))
            .collect();
        ids.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
        ids.into_iter()
            .take(limit)
            .map(|(id, _, _)| id.clone())
            .collect()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Frecency {
        match serde_json::from_str::<StoredFrecency>(text) {
            Ok(StoredFrecency::Current(frecency)) => frecency,
            Ok(StoredFrecency::Legacy(legacy)) => {
                let mut frecency = Frecency {
                    entries: legacy
                        .launches
                        .into_iter()
                        .map(|(id, launch)| {
                            (
                                id,
                                Launch {
                                    rank: f64::from(launch.count),
                                    last_used: launch.last,
                                },
                            )
                        })
                        .collect(),
                };
                frecency.age();
                frecency
            }
            Err(_) => Frecency::default(),
        }
    }

    fn age(&mut self) {
        let sum: f64 = self.entries.values().map(|launch| launch.rank).sum();
        if sum <= MAX_AGE {
            return;
        }
        let factor = 0.9 * MAX_AGE / sum;
        for launch in self.entries.values_mut() {
            launch.rank *= factor;
        }
        self.entries.retain(|_, launch| launch.rank >= 1.0);
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredFrecency {
    Current(Frecency),
    Legacy(LegacyFrecency),
}

#[derive(Deserialize)]
struct LegacyFrecency {
    launches: BTreeMap<String, LegacyLaunch>,
}

#[derive(Deserialize)]
struct LegacyLaunch {
    count: u32,
    last: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn score_after(age: u64) -> f64 {
        let mut frecency = Frecency::default();
        frecency.entries.insert(
            "app".into(),
            Launch {
                rank: 10.0,
                last_used: NOW,
            },
        );
        frecency.score("app", NOW + age)
    }

    #[test]
    fn top_lists_the_best_scores_first_and_ties_by_recency() {
        let mut frecency = Frecency::default();
        let now = 1_800_000_000;
        frecency.record("old", now - 2 * WEEK_SECS);
        frecency.record("old", now - 2 * WEEK_SECS);
        frecency.record("once", now - 10);
        frecency.record("twice", now - 20);
        frecency.record("twice", now - 20);
        frecency.record("latest", now);
        assert_eq!(frecency.top(now, 3), ["twice", "latest", "once"]);
        assert_eq!(frecency.top(now, 9).len(), 4);
    }

    #[test]
    fn recording_starts_at_one_and_adds_to_the_rank() {
        let mut frecency = Frecency::default();
        assert_eq!(frecency.score("app", NOW), 0.0);
        frecency.record("app", NOW);
        assert_eq!(frecency.score("app", NOW), 4.0);
        frecency.record("app", NOW + 10);
        let launch = frecency.entries.get("app");
        assert_eq!(launch.map(|launch| launch.rank), Some(2.0));
        assert_eq!(launch.map(|launch| launch.last_used), Some(NOW + 10));
    }

    #[test]
    fn aging_rescales_the_sum_and_prunes_entries_below_one() {
        let mut frecency = Frecency::default();
        frecency.entries.insert(
            "hot".into(),
            Launch {
                rank: MAX_AGE - 1.5,
                last_used: NOW,
            },
        );
        frecency.entries.insert(
            "cold".into(),
            Launch {
                rank: 1.0,
                last_used: NOW,
            },
        );
        frecency.record("hot", NOW);
        let sum: f64 = frecency.entries.values().map(|launch| launch.rank).sum();
        assert!(sum <= 0.9 * MAX_AGE + 1e-9, "sum after aging: {sum}");
        assert!(frecency.entries.values().all(|launch| launch.rank >= 1.0));
        assert!(!frecency.entries.contains_key("cold"));
        let expected = (MAX_AGE - 0.5) * 0.9 * MAX_AGE / (MAX_AGE + 0.5);
        let hot = frecency.entries.get("hot").map(|launch| launch.rank);
        assert!(hot.is_some_and(|rank| (rank - expected).abs() < 1e-9));
    }

    #[test]
    fn recency_bucket_boundaries_are_exclusive() {
        assert_eq!(score_after(HOUR_SECS - 1), 40.0);
        assert_eq!(score_after(HOUR_SECS), 20.0);
        assert_eq!(score_after(DAY_SECS - 1), 20.0);
        assert_eq!(score_after(DAY_SECS), 5.0);
        assert_eq!(score_after(WEEK_SECS - 1), 5.0);
        assert_eq!(score_after(WEEK_SECS), 2.5);
    }

    #[test]
    fn a_launch_in_the_future_uses_the_newest_bucket() {
        let mut frecency = Frecency::default();
        frecency.record("app", NOW + HOUR_SECS);
        assert_eq!(frecency.score("app", NOW), 4.0);
    }

    #[test]
    fn json_round_trips() {
        let mut frecency = Frecency::default();
        frecency.record("one", NOW);
        frecency.record("two", NOW - HOUR_SECS);
        frecency.record("two", NOW);
        assert_eq!(Frecency::from_json(&frecency.to_json()), frecency);
    }

    #[test]
    fn the_old_format_carries_counts_over() {
        let json = r#"{"launches":{"one":{"count":3,"last":1800000000},"two":{"count":2,"last":1799990000}}}"#;
        let loaded = Frecency::from_json(json);
        assert_eq!(
            loaded.entries.get("one").map(|launch| launch.rank),
            Some(3.0)
        );
        assert_eq!(
            loaded.entries.get("one").map(|launch| launch.last_used),
            Some(1_800_000_000)
        );
        assert_eq!(
            loaded.entries.get("two").map(|launch| launch.rank),
            Some(2.0)
        );
    }

    #[test]
    fn the_old_format_is_aged_when_loaded() {
        let json = r#"{"launches":{"hot":{"count":10000,"last":1800000000},"cold":{"count":1,"last":1800000000}}}"#;
        let loaded = Frecency::from_json(json);
        let sum: f64 = loaded.entries.values().map(|launch| launch.rank).sum();
        assert!(sum <= 0.9 * MAX_AGE + 1e-9, "sum after aging: {sum}");
        assert!(loaded.entries.contains_key("hot"));
        assert!(!loaded.entries.contains_key("cold"));
    }

    #[test]
    fn garbage_json_loads_empty() {
        for text in [
            "",
            "not json",
            "{}",
            r#"{"launches":[]"#,
            r#"{"entries":[]"#,
        ] {
            assert_eq!(Frecency::from_json(text), Frecency::default());
        }
    }
}
