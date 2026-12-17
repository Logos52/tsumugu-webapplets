//! Reviews spread over days. The dates belong to the learner, not to one applet, so every
//! applet that reviews a word sees and moves the same date.
//!
//! ```ignore
//! for (w, what) in review::due(&cx.store, cx.now) { /* ask */ }
//! let card = review::rate(cx, "桌子", Recall::Meaning, Rating::Good);
//! cx.announce(format!("Next review: {}", review::wait(&card, cx.now)));
//! ```

use ts_core::prelude::*;
pub use ts_sched::fsrs::{Card, Rating, Scheduler};

/// What is recalled about a word. Each has its own date, because a learner who knows the
/// meaning of a word may not be able to write it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Recall {
    /// Sees the characters, recalls the meaning.
    Meaning,
    /// Sees the characters, recalls the sound.
    Sound,
    /// Sees the meaning, recalls the characters.
    Form,
    Tone,
    Measure,
    /// Writes the character by hand. The word is then a single character.
    Write,
}

impl Recall {
    pub const ALL: [Recall; 6] = [Recall::Meaning, Recall::Sound, Recall::Form, Recall::Tone, Recall::Measure, Recall::Write];

    pub fn name(self) -> &'static str {
        match self {
            Recall::Meaning => "meaning",
            Recall::Sound => "sound",
            Recall::Form => "form",
            Recall::Tone => "tone",
            Recall::Measure => "measure",
            Recall::Write => "write",
        }
    }
    /// The key in [`Store::reviews`], for example `"桌子|meaning"`. For a card the learner
    /// made, pass the card's id in place of the word.
    pub fn key(self, w: &str) -> String {
        format!("{w}|{}", self.name())
    }
    pub fn read(key: &str) -> Option<(&str, Recall)> {
        let (w, name) = key.rsplit_once('|')?;
        Recall::ALL.into_iter().find(|r| r.name() == name).map(|r| (w, r))
    }
    pub fn skill(self) -> Skill {
        match self {
            Recall::Meaning | Recall::Sound | Recall::Form => Skill::Recall,
            Recall::Tone => Skill::Tone,
            Recall::Measure => Skill::Grammar,
            Recall::Write => Skill::Write,
        }
    }
}

/// The date of one review, or `None` when it was never asked.
pub fn card(store: &Store, w: &str, what: Recall) -> Option<Card> {
    store.reviews().get(&what.key(w)).copied()
}

/// Everything that is due now, the longest overdue first.
pub fn due(store: &Store, now: f64) -> Vec<(String, Recall)> {
    let all = store.reviews();
    let mut out: Vec<(f64, &str, Recall)> =
        all.iter().filter(|(_, c)| c.due <= now).filter_map(|(k, c)| Recall::read(k).map(|(w, r)| (c.due, w, r))).collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, w, r)| (w.to_string(), r)).collect()
}

/// Records how a review went and sets its next date.
pub fn rate<M: 'static>(cx: &mut Cx<M>, w: &str, what: Recall, rating: Rating) -> Card {
    rate_by(cx, w, what, rating, &Scheduler::default())
}

/// [`rate`] with other settings, for example without the steps of a few minutes.
pub fn rate_by<M: 'static>(cx: &mut Cx<M>, w: &str, what: Recall, rating: Rating, by: &Scheduler) -> Card {
    let next = by.next(&card(&cx.store, w, what).unwrap_or_default(), rating, cx.now, 0);
    cx.store.set_review(&what.key(w), next);
    cx.tell();
    next
}

/// How long until the review: "now", "10 min", "3 days".
pub fn wait(c: &Card, now: f64) -> String {
    Scheduler::due_label(c.due - now)
}
