//! Which reviews make up a level.

use ts_kit::packs::{ClassifiedNoun, ClassifierPack};
use ts_kit::prelude::*;

/// With fewer due reviews than this a level would be over after a few answers, so other
/// questions are offered beside them.
pub const FEW: usize = 5;

/// The three kinds of question that a level mixes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Character,
    Tone,
    Measure,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Character, Kind::Tone, Kind::Measure];

    /// `None` for handwriting, which needs a place to write.
    pub fn of(what: Recall) -> Option<Kind> {
        match what {
            Recall::Meaning | Recall::Sound | Recall::Form => Some(Kind::Character),
            Recall::Tone => Some(Kind::Tone),
            Recall::Measure => Some(Kind::Measure),
            Recall::Write => None,
        }
    }
    fn count(self, n: usize) -> String {
        let name = match self {
            Kind::Character => "character",
            Kind::Tone => "tone",
            Kind::Measure => "measure word",
        };
        format!("{n} {name}{}", if n == 1 { "" } else { "s" })
    }
}

/// What a review key is about: a card the learner made, a word of the list, or a word of the
/// dictionary that another applet put on the schedule.
pub fn subject(env: &Env, store: &Store, id: &str) -> Option<Word> {
    use ts_kit::lang::syllable::{parse_pinyin, parse_zhuyin};
    if let Some(c) = store.cards().iter().find(|c| c.id == id) {
        let syl = parse_zhuyin(&c.zy).or_else(|| parse_pinyin(&c.py)).unwrap_or_else(|| zh::syl(env, &c.w));
        return Some(Word { id: id.into(), w: c.w.clone(), syl, en: c.en.clone(), level: 1, ..Word::default() });
    }
    if let Some(w) = env.word(id) {
        return Some(w.clone());
    }
    let e = env.lex.get(id)?;
    let pos = e.pos.clone().unwrap_or_default();
    Some(Word { id: id.into(), w: e.w.clone(), syl: zh::syl(env, id), en: e.en.clone(), pos, level: 1, ..Word::default() })
}

pub fn noun<'a>(pack: &'a ClassifierPack, w: &str) -> Option<&'a ClassifiedNoun> {
    pack.nouns.iter().find(|n| n.w == w && !n.accept.is_empty())
}

/// True when this applet can ask for `what` about the word.
pub fn can_ask(pack: &ClassifierPack, w: &Word, what: Recall) -> bool {
    !w.w.is_empty()
        && !w.en.trim().is_empty()
        && match what {
            Recall::Meaning | Recall::Form => true,
            Recall::Sound => !w.syl.is_empty(),
            // A word with only neutral syllables has no tone to choose.
            Recall::Tone => w.syl.iter().any(|s| s.tone < 5),
            Recall::Measure => noun(pack, &w.w).is_some(),
            Recall::Write => false,
        }
}

type Item = (String, Recall);

/// The questions of a level, and where they come from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub keys: Vec<String>,
    /// How many of the questions are due, were practised before but are not due, are new.
    pub due: usize,
    pub older: usize,
    pub new: usize,
}

impl Plan {
    /// "3 characters, 3 tones and 3 measure words".
    pub fn contents(&self) -> String {
        let kinds: Vec<Kind> = self.keys.iter().filter_map(|k| Kind::of(Recall::read(k)?.1)).collect();
        let parts = Kind::ALL.into_iter().map(|k| (k, kinds.iter().filter(|x| **x == k).count())).filter(|(_, n)| *n > 0);
        list(&parts.map(|(k, n)| k.count(n)).collect::<Vec<_>>())
    }
}

/// "a, b and c".
pub fn list(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Everything on the schedule, sorted into what can be used now.
#[derive(Clone, Debug, Default)]
pub struct Schedule {
    /// The longest overdue first.
    due: Vec<Item>,
    /// Not due yet, practised longest ago first.
    older: Vec<Item>,
    /// Due, but only another applet can ask it.
    pub elsewhere: usize,
    /// When the next review falls due.
    pub next: Option<f64>,
}

impl Schedule {
    pub fn read(env: &Env, store: &Store, pack: &ClassifierPack, now: f64) -> Schedule {
        let mut out = Schedule::default();
        for (id, what) in review::due(store, now) {
            match subject(env, store, &id) {
                Some(w) if can_ask(pack, &w, what) => out.due.push((id, what)),
                Some(_) => out.elsewhere += 1,
                // The card was thrown away and only its date is left.
                None => {}
            }
        }
        let mut older: Vec<(f64, f64, Item)> = store
            .reviews()
            .iter()
            .filter(|(_, c)| c.due > now)
            .filter_map(|(k, c)| Recall::read(k).map(|(id, what)| (c.last, c.due, (id.to_string(), what))))
            .filter(|(_, _, (id, what))| subject(env, store, id).is_some_and(|w| can_ask(pack, &w, *what)))
            .collect();
        older.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.next = older.iter().map(|x| x.1).min_by(f64::total_cmp);
        out.older = older.into_iter().map(|x| x.2).collect();
        out
    }
    pub fn due(&self) -> usize {
        self.due.len()
    }
    pub fn is_empty(&self) -> bool {
        self.due.is_empty() && self.older.is_empty()
    }
    /// Only what is due, `n` at most.
    pub fn only_due(&self, n: usize) -> Plan {
        let mut keys = Vec::new();
        take(&mut keys, &self.due, n);
        Plan { due: keys.len(), keys: names(&keys), ..Plan::default() }
    }
    /// What is due, then what was practised longest ago. When that is still too little, new
    /// questions about easy words fill the level.
    pub fn filled(&self, env: &Env, pack: &ClassifierPack, n: usize) -> Plan {
        let mut keys = Vec::new();
        take(&mut keys, &self.due, n);
        let due = keys.len();
        take(&mut keys, &self.older, n);
        let older = keys.len() - due;
        if keys.len() < FEW.min(n) {
            let seen: BTreeSet<&Item> = self.due.iter().chain(&self.older).collect();
            let new: Vec<Item> = first_set(env, pack).into_iter().filter(|i| !seen.contains(i)).collect();
            take(&mut keys, &new, n);
        }
        Plan { due, older, new: keys.len() - due - older, keys: names(&keys) }
    }
}

fn names(items: &[Item]) -> Vec<String> {
    items.iter().map(|(id, what)| what.key(id)).collect()
}

/// Questions for a learner who has no reviews, from easy to hard.
fn first_set(env: &Env, pack: &ClassifierPack) -> Vec<Item> {
    let mut words: Vec<&Word> = env.words.iter().collect();
    words.sort_by_key(|w| w.level);
    // 個 fits so many nouns that asking for it teaches little at the start.
    let telling = |w: &str| noun(pack, w).is_some_and(|n| n.accept[0] != "個");
    let mut out: Vec<Item> = Vec::new();
    for w in &words {
        for what in [Recall::Meaning, Recall::Tone, Recall::Measure] {
            if can_ask(pack, w, what) && (what != Recall::Measure || telling(&w.w)) {
                out.push((w.w.clone(), what));
            }
        }
    }
    if !out.iter().any(|(_, what)| *what == Recall::Measure) {
        out.extend(pack.nouns.iter().filter(|n| telling(&n.w) && env.lex.get(&n.w).is_some()).map(|n| (n.w.clone(), Recall::Measure)));
    }
    out
}

/// Moves questions from `from` to `out` until it has `n`. The kind that `out` has least of
/// comes next, so every kind that is there gets its share. In a kind the order of `from`
/// counts, but a word that is not in the level yet goes first.
fn take(out: &mut Vec<Item>, from: &[Item], n: usize) {
    while out.len() < n {
        let mut kinds = Kind::ALL;
        kinds.sort_by_key(|k| out.iter().filter(|(_, what)| Kind::of(*what) == Some(*k)).count());
        let next = kinds.into_iter().find_map(|k| {
            let mut left = from.iter().filter(|i| Kind::of(i.1) == Some(k) && !out.contains(i));
            left.clone().find(|i| out.iter().all(|o| o.0 != i.0)).or_else(|| left.next())
        });
        let Some(next) = next else { return };
        out.push(next.clone());
    }
}

/// Mixes the questions, so that the same kind does not come twice in a row when there is
/// another one to take.
pub fn mix(rng: &mut Rng, keys: &mut [String]) {
    let kind = |k: &String| Recall::read(k).and_then(|(_, what)| Kind::of(what));
    rng.shuffle(keys);
    for i in 1..keys.len() {
        if kind(&keys[i]) == kind(&keys[i - 1])
            && let Some(j) = (i + 1..keys.len()).find(|j| kind(&keys[*j]) != kind(&keys[i - 1]))
        {
            keys.swap(i, j);
        }
    }
    // Two questions about one word: the first must not give away the answer of the second.
    let rank = |k: &String| Recall::read(k).map(|(id, what)| (id.to_string(), what));
    for i in 0..keys.len() {
        for j in i + 1..keys.len() {
            if let (Some(a), Some(b)) = (rank(&keys[i]), rank(&keys[j]))
                && a.0 == b.0
                && a.1 > b.1
            {
                keys.swap(i, j);
            }
        }
    }
}
