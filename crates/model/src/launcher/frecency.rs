//! Launch counts and recency, decayed and capped for the launcher's ranking.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

const CAP: usize = 500;
const DECAY_STEP_SECS: u64 = 3 * 24 * 60 * 60;
const MAX_DECAY_STEPS: u64 = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Launch {
    count: u32,
    last: u64,
}

/// How often and how recently entries were launched. Recency halves every three whole days
/// (259,200 seconds); a launch newer than `now` counts as if it happened at `now`. At most 500
/// ids are kept, dropping the lowest-weighted when a new one arrives.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frecency {
    launches: BTreeMap<String, Launch>,
}

impl Frecency {
    pub fn record(&mut self, id: &str, now: u64) {
        let launch = self.launches.entry(id.into()).or_default();
        launch.count = launch.count.saturating_add(1);
        launch.last = now;
        self.cap_at(now);
    }

    pub fn weight(&self, id: &str, now: u64) -> f32 {
        self.launches
            .get(id)
            .map_or(0.0, |launch| weight_at(launch, now))
    }

    pub fn forget(&mut self, id: &str) {
        self.launches.remove(id);
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Frecency {
        let mut frecency: Frecency = serde_json::from_str(text).unwrap_or_default();
        let reference = frecency
            .launches
            .values()
            .map(|launch| launch.last)
            .max()
            .unwrap_or(0);
        frecency.cap_at(reference);
        frecency
    }

    fn cap_at(&mut self, reference: u64) {
        let excess = self.launches.len().saturating_sub(CAP);
        if excess == 0 {
            return;
        }
        let mut weighted: Vec<(f32, u64, String)> = self
            .launches
            .iter()
            .map(|(id, launch)| (weight_at(launch, reference), launch.last, id.clone()))
            .collect();
        weighted.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        for (_, _, id) in weighted.into_iter().take(excess) {
            self.launches.remove(&id);
        }
    }
}

fn weight_at(launch: &Launch, now: u64) -> f32 {
    let age = now.saturating_sub(launch.last);
    let steps = (age / DECAY_STEP_SECS).min(MAX_DECAY_STEPS) as i32;
    launch.count as f32 * 0.5f32.powi(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    #[test]
    fn a_launch_counts_and_decays_by_three_day_steps() {
        let mut frecency = Frecency::default();
        assert_eq!(frecency.weight("app", NOW), 0.0);
        frecency.record("app", NOW);
        assert_eq!(frecency.weight("app", NOW), 1.0);
        assert_eq!(frecency.weight("app", NOW + DECAY_STEP_SECS - 1), 1.0);
        assert_eq!(frecency.weight("app", NOW + DECAY_STEP_SECS), 0.5);
        assert_eq!(frecency.weight("app", NOW + 2 * DECAY_STEP_SECS), 0.25);
        frecency.record("app", NOW + 2 * DECAY_STEP_SECS);
        assert_eq!(frecency.weight("app", NOW + 2 * DECAY_STEP_SECS), 2.0);
    }

    #[test]
    fn a_launch_in_the_future_counts_as_now() {
        let mut frecency = Frecency::default();
        frecency.record("app", NOW + 10 * DECAY_STEP_SECS);
        assert_eq!(frecency.weight("app", NOW), 1.0);
    }

    #[test]
    fn forget_removes_a_launch() {
        let mut frecency = Frecency::default();
        frecency.record("app", NOW);
        frecency.forget("app");
        assert_eq!(frecency.weight("app", NOW), 0.0);
        frecency.forget("missing");
    }

    #[test]
    fn json_round_trips_and_bad_json_is_empty() {
        let mut frecency = Frecency::default();
        frecency.record("one", NOW);
        frecency.record("two", NOW - DECAY_STEP_SECS);
        frecency.record("two", NOW);
        assert_eq!(Frecency::from_json(&frecency.to_json()), frecency);
        assert_eq!(Frecency::from_json("not json"), Frecency::default());
        assert_eq!(
            Frecency::from_json(r#"{"launches":[]"#),
            Frecency::default()
        );
    }

    #[test]
    fn the_cap_drops_the_lowest_weight() {
        let mut frecency = Frecency::default();
        frecency.record("victim", NOW - DECAY_STEP_SECS);
        for index in 0..CAP - 1 {
            frecency.record(&format!("app{index}"), NOW);
        }
        frecency.record("new", NOW);
        assert_eq!(frecency.weight("victim", NOW), 0.0);
        assert!(frecency.weight("app1", NOW) > 0.0);
        assert!(frecency.weight("new", NOW) > 0.0);
    }

    #[test]
    fn json_is_capped_when_loaded() {
        let launches = (0..CAP + 20)
            .map(|index| format!(r#""app{index}":{{"count":1,"last":{NOW}}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(r#"{{"launches":{{{launches}}}}}"#);
        let loaded = Frecency::from_json(&json);
        assert_eq!(loaded.to_json().matches(r#""count""#).count(), CAP);
    }
}
