//! Which cards a session has, and what is on each of them.

use ts_kit::prelude::*;
use ts_kit::sched::fsrs;

/// The three directions, from the easiest to the hardest. A word starts with the first one.
pub const DIRS: [Recall; 3] = [Recall::Meaning, Recall::Sound, Recall::Form];

/// What a card can show. A word of the list and a card the learner made look the same here.
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub w: String,
    pub syl: Vec<Syl>,
    pub en: String,
    /// Sentence and its translation, on cards the learner made.
    pub sentence: Option<(String, String)>,
}

impl Fact {
    /// Finds what a review key is about: a card the learner made, a word of the list, or a
    /// word of the dictionary that another applet put on the schedule.
    pub fn find(env: &Env, store: &Store, id: &str) -> Option<Fact> {
        use ts_kit::lang::syllable::{parse_pinyin, parse_zhuyin};
        if let Some(c) = store.cards().iter().find(|c| c.id == id) {
            let syl = parse_zhuyin(&c.zy).or_else(|| parse_pinyin(&c.py)).unwrap_or_else(|| zh::syl(env, &c.w));
            let sentence = c.sentence.clone().map(|s| (s, c.sentence_en.clone().unwrap_or_default()));
            return Some(Fact { w: c.w.clone(), syl, en: c.en.clone(), sentence });
        }
        if let Some(w) = env.word(id) {
            return Some(Fact { w: w.w.clone(), syl: w.syl.clone(), en: w.en.clone(), sentence: None });
        }
        let e = env.lex.get(id)?;
        Some(Fact { w: e.w.clone(), syl: zh::syl(env, id), en: e.en.clone(), sentence: None })
    }
    /// A card without a reading cannot ask for the sound, and so on.
    pub fn fits(&self, dir: Recall) -> bool {
        match dir {
            Recall::Sound => !self.syl.is_empty(),
            _ => !self.en.trim().is_empty() && !self.w.is_empty(),
        }
    }
}

/// The review keys of a session, such as `"桌子|meaning"`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub due: Vec<String>,
    pub new: Vec<String>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.due.is_empty() && self.new.is_empty()
    }
    pub fn keys(self) -> Vec<String> {
        self.due.into_iter().chain(self.new).collect()
    }
}

/// Everything that is due in the directions `dirs`, and at most `max_new` cards that were
/// never asked. A word brings only one new card to a session, because the back of one card
/// would give away the next. Its next direction follows when the ones before it have reached
/// intervals of days.
pub fn plan(env: &Env, store: &Store, now: f64, dirs: &[Recall], max_new: usize) -> Plan {
    let rank = |d: Recall| DIRS.iter().position(|x| *x == d);
    let can = |id: &str, d: Recall| Fact::find(env, store, id).is_some_and(|f| f.fits(d));
    let mut due: Vec<(String, Recall)> = review::due(store, now).into_iter().filter(|(id, d)| dirs.contains(d) && can(id, *d)).collect();
    // Cards of the same word stand far apart, and the meaning is asked before the cards that show it.
    due.sort_by_key(|(_, d)| rank(*d));

    let all = store.reviews();
    let cards = store.cards();
    let mut words: Vec<&Word> = env.words.iter().collect();
    words.sort_by_key(|w| w.level);
    let (mut next, mut fresh) = (Vec::new(), Vec::new());
    for id in cards.iter().map(|c| c.id.as_str()).chain(words.iter().map(|w| w.w.as_str())) {
        let Some(d) = DIRS.into_iter().find(|d| dirs.contains(d) && !all.contains_key(&d.key(id)) && can(id, *d)) else { continue };
        let old: Vec<&review::Card> = DIRS.iter().filter_map(|d| all.get(&d.key(id))).collect();
        if old.is_empty() {
            fresh.push(d.key(id));
        } else if old.iter().all(|c| c.state == fsrs::State::Review && c.due > now) {
            next.push(d.key(id));
        }
    }
    // Half for words that go on to their next direction, half for words never seen.
    let (half, n) = (max_new / 2, max_new);
    let first = fresh.len().min(n - half.min(next.len()));
    next.truncate(n - first);
    fresh.truncate(first);
    Plan { due: due.iter().map(|(id, d)| d.key(id)).collect(), new: next.into_iter().chain(fresh).collect() }
}

/// When the next card of these directions falls due. `None` when none has a date.
pub fn next_due(env: &Env, store: &Store, dirs: &[Recall]) -> Option<f64> {
    let all = store.reviews();
    let mine = all.iter().filter(|(k, _)| Recall::read(k).is_some_and(|(id, d)| dirs.contains(&d) && Fact::find(env, store, id).is_some()));
    mine.map(|(_, c)| c.due).min_by(f64::total_cmp)
}
