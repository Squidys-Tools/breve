//! The calculations kept for the history page: newest first, each question once, at most
//! `LIMIT`, searched by question and answer.

use serde::{Deserialize, Serialize};

pub const LIMIT: usize = 100;

/// One calculation that was copied or reused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Past {
    pub question: String,
    pub answer: String,
    /// Seconds since 1970.
    pub at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History(Vec<Past>);

impl History {
    pub fn entries(&self) -> &[Past] {
        &self.0
    }

    /// Keep a calculation first; the same question asked again moves up with its new answer.
    pub fn record(&mut self, question: &str, answer: &str, at: u64) {
        let question = question.trim();
        if question.is_empty() {
            return;
        }
        self.0.retain(|past| past.question != question);
        self.0.insert(
            0,
            Past {
                question: question.to_string(),
                answer: answer.to_string(),
                at,
            },
        );
        self.0.truncate(LIMIT);
    }

    pub fn remove(&mut self, question: &str) {
        self.0.retain(|past| past.question != question);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// The calculations whose question or answer holds every word of `query`, ignoring case.
    pub fn matching(&self, query: &str) -> Vec<&Past> {
        let query = query.to_lowercase();
        self.0
            .iter()
            .filter(|past| {
                let text = format!("{} {}", past.question, past.answer).to_lowercase();
                query.split_whitespace().all(|word| text.contains(word))
            })
            .collect()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> History {
        let mut history: History = serde_json::from_str(text).unwrap_or_default();
        history.0.truncate(LIMIT);
        history
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_asked_again_moves_up_once() {
        let mut history = History::default();
        history.record("2 + 2", "4", 1);
        history.record("10ft in m", "3.048 m", 2);
        history.record(" 2 + 2 ", "4", 3);
        let questions: Vec<&str> = history
            .entries()
            .iter()
            .map(|past| past.question.as_str())
            .collect();
        assert_eq!(questions, ["2 + 2", "10ft in m"]);
        assert_eq!(history.entries()[0].at, 3);
    }

    #[test]
    fn history_keeps_the_newest_hundred() {
        let mut history = History::default();
        for at in 0..150 {
            history.record(&format!("{at} + 1"), "", at);
        }
        assert_eq!(history.entries().len(), LIMIT);
        assert_eq!(history.entries()[0].question, "149 + 1");
    }

    #[test]
    fn a_search_finds_questions_and_answers() {
        let mut history = History::default();
        history.record("10ft in m", "3.048 m", 1);
        history.record("15% tip on $80", "$92", 2);
        assert_eq!(history.matching("ft").len(), 1);
        assert_eq!(history.matching("$92")[0].question, "15% tip on $80");
        assert_eq!(history.matching("").len(), 2);
        history.remove("10ft in m");
        assert_eq!(history.matching("ft").len(), 0);
    }

    #[test]
    fn json_round_trips_and_bad_json_is_empty() {
        let mut history = History::default();
        history.record("2 + 2", "4", 1);
        assert_eq!(History::from_json(&history.to_json()), history);
        assert_eq!(History::from_json("nope"), History::default());
    }
}
