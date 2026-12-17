//! Which words are known, how much of a text they cover, and level summaries.

use serde::{Deserialize, Serialize};

/// The learner's mark on a word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    New,
    Learning,
    Known,
}

/// The share of tokens that are known, from 0 to 1. Returns 0 when there are no tokens.
pub fn coverage(known: usize, all: usize) -> f64 {
    if all == 0 { 0.0 } else { known.min(all) as f64 / all as f64 }
}

/// Word counts by status. Each occurrence of a word counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    pub new: usize,
    pub learning: usize,
    pub known: usize,
}

impl Tally {
    /// All words counted.
    pub fn all(&self) -> usize {
        self.new + self.learning + self.known
    }

    /// The share of words that are known, from 0 to 1.
    pub fn coverage(&self) -> f64 {
        coverage(self.known, self.all())
    }
}

/// Counts the words of a text by status. Tokens with no letter, character or digit,
/// such as 。 and 「, are skipped.
pub fn tally<'a>(tokens: impl IntoIterator<Item = &'a str>, status: impl Fn(&str) -> Status) -> Tally {
    let mut t = Tally::default();
    for token in tokens {
        if token.chars().any(char::is_alphanumeric) {
            match status(token) {
                Status::New => t.new += 1,
                Status::Learning => t.learning += 1,
                Status::Known => t.known += 1,
            }
        }
    }
    t
}

/// A summary of recent answers on one topic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    /// No answers yet.
    #[default]
    NotStarted,
    /// Fewer than 3 answers, or a score below 0.6.
    Attempted,
    /// At least 3 answers and a score of 0.6 or more.
    Familiar,
    /// At least 5 answers and a score of 0.8 or more.
    Proficient,
    /// At least 8 answers, a score of 0.9 or more, no hints, and the last 3 answers right.
    Mastered,
}

/// Only this many of the newest answers count, so early mistakes stop counting.
pub const RECENT: usize = 10;

/// The level shown by recent answers.
///
/// `results` holds right and wrong answers, oldest first; the last [`RECENT`] count.
/// `hints` is how many of those answers were given after a hint. The score is
/// (right answers - hints / 2) / answers. The thresholds are on [`Level`].
pub fn level_from(results: &[bool], hints: u32) -> Level {
    let recent = &results[results.len().saturating_sub(RECENT)..];
    let n = recent.len();
    if n == 0 {
        return Level::NotStarted;
    }
    let right = recent.iter().filter(|&&r| r).count() as i64;
    // Counted in twentieths of an answer so that the thresholds are exact.
    let score = 20 * right - 10 * i64::from(hints);
    let at_least = |tenths: i64| score >= 2 * tenths * n as i64;
    if n >= 8 && at_least(9) && hints == 0 && recent.iter().rev().take(3).all(|&r| r) {
        Level::Mastered
    } else if n >= 5 && at_least(8) {
        Level::Proficient
    } else if n >= 3 && at_least(6) {
        Level::Familiar
    } else {
        Level::Attempted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(w: &str) -> Status {
        match w {
            "我" | "今天" | "去" | "吃" => Status::Known,
            "夜市" => Status::Learning,
            _ => Status::New,
        }
    }

    #[test]
    fn tally_counts_words_and_skips_punctuation() {
        let text = ["我", "今天", "去", "夜市", "吃", "蚵仔煎", "，", "「", "好吃", "」", "！", "……"];
        let t = tally(text, status);
        assert_eq!(t, Tally { new: 2, learning: 1, known: 4 });
        assert_eq!(t.coverage(), 4.0 / 7.0);
    }

    #[test]
    fn repeated_words_count_each_time() {
        assert_eq!(tally(["我", "我", "蚵仔煎"], status).coverage(), 2.0 / 3.0);
    }

    #[test]
    fn coverage_limits() {
        assert_eq!(coverage(0, 0), 0.0);
        assert_eq!(coverage(49, 50), 0.98);
        assert_eq!(coverage(7, 5), 1.0);
        assert_eq!(tally(["。"], status).coverage(), 0.0);
    }

    fn answers(text: &str) -> Vec<bool> {
        text.chars().map(|c| c == '1').collect()
    }

    #[test]
    fn levels_at_each_threshold() {
        let cases = [
            ("", 0, Level::NotStarted),
            ("1", 0, Level::Attempted),
            ("11", 0, Level::Attempted),
            ("0000000000", 0, Level::Attempted),
            ("111", 0, Level::Familiar),
            ("01011", 0, Level::Familiar),
            ("01010", 0, Level::Attempted),
            ("1111", 0, Level::Familiar),
            ("11110", 0, Level::Proficient),
            ("1111111", 0, Level::Proficient),
            ("11111111", 0, Level::Mastered),
            ("01111111", 0, Level::Proficient),
            ("0111111111", 0, Level::Mastered),
            ("1111111101", 0, Level::Proficient),
            ("1111111111", 1, Level::Proficient),
            ("1111111111", 4, Level::Proficient),
            ("1111111111", 5, Level::Familiar),
            ("1111111111", 99, Level::Attempted),
        ];
        for (text, hints, want) in cases {
            assert_eq!(level_from(&answers(text), hints), want, "{text} {hints}");
        }
    }

    #[test]
    fn only_the_last_ten_answers_count() {
        assert_eq!(level_from(&answers("00000000001111111111"), 0), Level::Mastered);
        assert_eq!(level_from(&answers("11111111110000000000"), 0), Level::Attempted);
    }

    #[test]
    fn saved_names() {
        assert_eq!(serde_json::to_string(&[Status::New, Status::Learning, Status::Known]).unwrap(), r#"["new","learning","known"]"#);
        assert_eq!(serde_json::to_string(&Level::NotStarted).unwrap(), r#""not-started""#);
        assert!(Level::Proficient > Level::Familiar);
    }
}
