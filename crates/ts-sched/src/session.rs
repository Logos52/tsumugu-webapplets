//! Successive relearning: an item stays in the session until it has been right
//! a set number of times.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// How many other items come before a missed item returns, when there are that many.
/// With an immediate repeat the answer would still be on the learner's mind.
const MISS_GAP: usize = 2;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry<T> {
    value: T,
    target: u32,
    right: u32,
    misses: u32,
}

impl<T> Entry<T> {
    fn met(&self) -> bool {
        self.right >= self.target
    }
}

/// What an answer did to the item at the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// The item reached its target and left the queue.
    Met,
    /// The answer was right, but the item needs more right answers.
    Again,
    /// The answer was wrong, and the item will return.
    Missed,
}

/// Counts for a progress display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    /// Items that met their target.
    pub met: usize,
    /// All items in the session.
    pub items: usize,
    /// Right answers that count toward targets.
    pub right: u32,
    /// Right answers needed to meet every target.
    pub needed: u32,
    /// Wrong answers.
    pub misses: u32,
}

/// One session over a list of items.
///
/// Right answers add up. A miss does not remove the ones already given.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Relearn<T> {
    entries: Vec<Entry<T>>,
    /// Indexes into `entries`, next item first. An index appears at most once.
    queue: VecDeque<usize>,
}

impl<T> Relearn<T> {
    /// A session in which every item has the same target, usually 1 or 3.
    /// A target of 0 counts as 1.
    pub fn new(items: impl IntoIterator<Item = T>, target: u32) -> Self {
        Self::with_targets(items.into_iter().map(|item| (item, target)))
    }

    /// A session with a target for each item, for example 3 for new words and 1 for old ones.
    pub fn with_targets(items: impl IntoIterator<Item = (T, u32)>) -> Self {
        let entries: Vec<_> =
            items.into_iter().map(|(value, target)| Entry { value, target: target.max(1), right: 0, misses: 0 }).collect();
        let queue = (0..entries.len()).collect();
        Relearn { entries, queue }
    }

    /// The item to ask now, or `None` when the session is over.
    pub fn peek(&self) -> Option<&T> {
        self.queue.front().and_then(|&i| self.entries.get(i)).map(|e| &e.value)
    }

    /// Records the answer to the item from [`peek`](Self::peek) and moves on.
    /// Returns `None` when the session is already over.
    ///
    /// An item that needs more right answers goes to the back of the queue. A missed
    /// item returns after two other items, or after all the others when fewer remain.
    pub fn answer(&mut self, correct: bool) -> Option<Outcome> {
        let index = self.queue.pop_front()?;
        let entry = self.entries.get_mut(index)?;
        if !correct {
            entry.misses = entry.misses.saturating_add(1);
            self.queue.insert(MISS_GAP.min(self.queue.len()), index);
            return Some(Outcome::Missed);
        }
        entry.right = entry.right.saturating_add(1);
        if entry.met() {
            Some(Outcome::Met)
        } else {
            self.queue.push_back(index);
            Some(Outcome::Again)
        }
    }

    /// True when no item is left to ask.
    pub fn is_done(&self) -> bool {
        self.peek().is_none()
    }

    /// Counts so far.
    pub fn progress(&self) -> Progress {
        let mut p = Progress { items: self.entries.len(), ..Progress::default() };
        for e in &self.entries {
            p.met += usize::from(e.met());
            p.right = p.right.saturating_add(e.right);
            p.needed = p.needed.saturating_add(e.target);
            p.misses = p.misses.saturating_add(e.misses);
        }
        p
    }

    /// Items that met their target, in the order they were given.
    pub fn met(&self) -> Vec<&T> {
        self.select(true)
    }

    /// Items that have not met their target, in the order they were given.
    /// These belong in the next session.
    pub fn unmet(&self) -> Vec<&T> {
        self.select(false)
    }

    /// Ends the session now and returns the unmet items for the next one.
    pub fn finish_early(&mut self) -> Vec<&T> {
        self.queue.clear();
        self.unmet()
    }

    fn select(&self, met: bool) -> Vec<&T> {
        self.entries.iter().filter(|e| e.met() == met).map(|e| &e.value).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    const WORDS: [&str; 5] = ["捷運", "便當", "悠遊卡", "垃圾", "腳踏車"];

    #[test]
    fn missed_item_returns_after_exactly_two_others() {
        let mut s = Relearn::new(WORDS, 1);
        assert_eq!(s.answer(false), Some(Outcome::Missed));
        assert_eq!(s.peek(), Some(&"便當"));
        s.answer(true);
        assert_eq!(s.peek(), Some(&"悠遊卡"));
        s.answer(true);
        assert_eq!(s.peek(), Some(&"捷運"));
    }

    #[test]
    fn missed_item_returns_when_fewer_than_two_others_remain() {
        let mut s = Relearn::new(["捷運", "便當"], 1);
        s.answer(false);
        assert_eq!(s.peek(), Some(&"便當"));
        s.answer(true);
        assert_eq!(s.peek(), Some(&"捷運"));
        s.answer(false);
        assert_eq!(s.peek(), Some(&"捷運"), "the only item left comes straight back");
        assert_eq!(s.answer(true), Some(Outcome::Met));
        assert!(s.is_done());
        assert_eq!(s.answer(true), None);
    }

    #[test]
    fn target_three_needs_three_right_answers_and_a_miss_keeps_them() {
        let mut s = Relearn::new(["垃圾"], 3);
        assert_eq!(s.answer(true), Some(Outcome::Again));
        assert_eq!(s.answer(true), Some(Outcome::Again));
        assert_eq!(s.answer(false), Some(Outcome::Missed));
        assert_eq!(s.answer(true), Some(Outcome::Met));
        assert_eq!(s.progress(), Progress { met: 1, items: 1, right: 3, needed: 3, misses: 1 });
    }

    #[test]
    fn finish_early_returns_unmet_items_and_ends_the_session() {
        let mut s = Relearn::with_targets([("捷運", 1), ("便當", 3), ("悠遊卡", 1)]);
        s.answer(true);
        s.answer(true);
        assert_eq!(s.finish_early(), [&"便當", &"悠遊卡"]);
        assert_eq!(s.met(), [&"捷運"]);
        assert_eq!(s.peek(), None);
        assert_eq!(s.answer(true), None);
        assert_eq!(s.progress().right, 2);
    }

    #[test]
    fn spacing_and_totals_hold_for_random_answers() {
        for seed in 0..200 {
            let mut rng = Rng::new(seed);
            let target = if seed % 2 == 0 { 1 } else { 3 };
            let mut s = Relearn::new(WORDS, target);
            // For each missed word: the other words asked since the miss.
            let mut since: Vec<(&str, Vec<&str>)> = Vec::new();
            let mut steps = 0;
            while let Some(&word) = s.peek() {
                steps += 1;
                assert!(steps < 1_000, "session does not end");
                if let Some(at) = since.iter().position(|(w, _)| *w == word) {
                    let (_, others) = since.remove(at);
                    let left = s.progress().items - s.progress().met - 1;
                    assert!(others.len() >= 2 || left < 2, "{word} after {others:?}");
                }
                for (_, others) in &mut since {
                    if !others.contains(&word) {
                        others.push(word);
                    }
                }
                let correct = rng.f64() < 0.7;
                s.answer(correct);
                if !correct {
                    since.push((word, Vec::new()));
                }
            }
            let p = s.progress();
            assert_eq!((p.met, p.right, p.needed), (5, 5 * target, 5 * target));
            assert!(s.unmet().is_empty());
        }
    }

    #[test]
    fn empty_session_is_done() {
        let s = Relearn::<&str>::new([], 3);
        assert!(s.is_done());
        assert_eq!(s.progress(), Progress::default());
    }

    #[test]
    fn saved_session_continues_where_it_stopped() {
        let mut s = Relearn::new(WORDS.map(String::from), 1);
        s.answer(false);
        let text = serde_json::to_string(&s).unwrap();
        let mut back: Relearn<String> = serde_json::from_str(&text).unwrap();
        back.answer(true);
        back.answer(true);
        assert_eq!(back.peek().map(String::as_str), Some("捷運"));
    }

    #[test]
    fn saved_data_with_a_bad_index_does_not_panic() {
        let text = r#"{"entries":[{"value":"捷運","target":1,"right":0,"misses":0}],"queue":[9]}"#;
        let mut s: Relearn<String> = serde_json::from_str(text).unwrap();
        assert!(s.is_done());
        assert_eq!(s.answer(true), None);
    }
}
