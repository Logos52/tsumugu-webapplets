//! Where every word stands, worked out from the results of all applets.
//!
//! The log of results keeps only the newest ones. The results that moved a word are few, so
//! this applet saves them, and a word stays on its rung after its old results have left the log.

use std::collections::{BTreeMap, BTreeSet};
use ts_core::time;
use ts_kit::lang::script::is_han;
use ts_kit::prelude::*;
use ts_kit::sched::ladder::{Change, Evidence, Ladder};

/// Names of the places a word can stand on, from the ground up.
pub const RUNGS: [&str; 5] = ["Not met yet", "Seen", "Recognised", "Recalled", "Produced in a sentence"];

/// What takes a word up to each place.
pub const TAKES: [&str; 5] = [
    "No result yet.",
    "Any first result with the word.",
    "Pick it among several.",
    "Give its meaning or its sound from memory.",
    "Use it in a sentence of your own.",
];

/// One result, with only what a ladder needs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub at: f64,
    /// Slug of the applet it came from.
    pub by: String,
    /// `None` when the result shows only that the learner met the word.
    pub skill: Option<Skill>,
    pub right: bool,
}

/// A result that changed something, or the first one.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub entry: Entry,
    pub change: Change,
}

/// What is known about one word. The handwriting side is kept by character, in [`Books::hand`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    pub ladder: Ladder,
    pub moves: Vec<Move>,
}

/// The saved results by word, and by character for handwriting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub words: BTreeMap<String, KeptWord>,
    pub hand: BTreeMap<String, Vec<Entry>>,
}

/// The rung is written down for whoever reads the exported file; the moves bring it back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeptWord {
    pub ladder: Ladder,
    pub moves: Vec<Entry>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Books {
    pub words: BTreeMap<String, Book>,
    pub hand: BTreeMap<String, Vec<Move>>,
}

/// What a result says about a word. A right answer after a hint shows only that the word was
/// met, because no rung is for answers with help.
pub fn evidence(skill: Option<Skill>, right: bool) -> Evidence {
    match skill {
        Some(Skill::Recognise | Skill::Listen) => Evidence::Recognise(right),
        Some(Skill::Recall | Skill::Type) => Evidence::Recall(right),
        Some(Skill::Produce) => Evidence::Produce(right),
        Some(Skill::Tone) => Evidence::Tone(right),
        _ => Evidence::Seen,
    }
}

impl Books {
    /// Works everything out from the saved results that are older than the log, and the log.
    pub fn read(log: &[AppletResult], kept: &Kept) -> Books {
        let mut b = Books::default();
        let first = log.iter().find_map(|r| time::from_iso(&r.at)).unwrap_or(f64::INFINITY);
        for (w, k) in &kept.words {
            for e in k.moves.iter().filter(|e| e.at < first) {
                b.word(w, e.clone());
            }
        }
        for (c, list) in &kept.hand {
            for e in list.iter().filter(|e| e.at < first) {
                b.write(c, e.clone());
            }
        }
        for r in log {
            b.result(r);
        }
        b
    }

    pub fn result(&mut self, r: &AppletResult) {
        let (Some(w), Some(at)) = (r.note("word"), time::from_iso(&r.at)) else { return };
        let right = r.correct.unwrap_or(false);
        let helped = right && r.hints_used.unwrap_or(0) > 0;
        let skill = r.skill().filter(|_| r.correct.is_some() && !helped);
        let e = Entry { at, by: r.applet.clone(), skill, right };
        if skill == Some(Skill::Write) {
            for c in w.chars().filter(|c| is_han(*c)) {
                self.write(&c.to_string(), e.clone());
            }
        }
        // A character that was written inside a word: the word itself was met, too.
        if let Some(around) = r.note("in").filter(|a| *a != w) {
            self.word(around, Entry { skill: None, ..e.clone() });
        }
        self.word(w, e);
    }

    /// Takes in one result for a word and says what it changed.
    pub fn word(&mut self, w: &str, e: Entry) -> Change {
        let first = !self.words.contains_key(w);
        let book = self.words.entry(w.to_string()).or_default();
        let change = book.ladder.apply(evidence(e.skill, e.right));
        if first || change != Change::Same {
            book.moves.push(Move { entry: e, change });
        }
        change
    }

    /// One character was written by hand, from memory.
    pub fn write(&mut self, c: &str, e: Entry) {
        let list = self.hand.entry(c.to_string()).or_default();
        let before = list.last().is_some_and(|m| m.entry.right);
        if before != e.right {
            let change = Change::Writing(e.right);
            list.push(Move { entry: e, change });
        }
        if list.is_empty() {
            self.hand.remove(c);
        }
    }

    /// A word counts as written by hand when the last try at each of its characters was right.
    pub fn by_hand(&self, w: &str) -> bool {
        let mut han = w.chars().filter(|c| is_han(*c)).peekable();
        let can = |c: char| self.hand.get(c.encode_utf8(&mut [0; 4])).and_then(|l| l.last()).is_some_and(|m| m.entry.right);
        han.peek().is_some() && han.all(can)
    }

    pub fn ladder(&self, w: &str) -> Ladder {
        let mut l = self.words.get(w).map(|b| b.ladder).unwrap_or_default();
        l.apply(Evidence::Write(self.by_hand(w)));
        l
    }

    /// Where the word stands: 0 on the ground, 1 to 4 on a rung.
    pub fn step(&self, w: &str) -> usize {
        self.words.get(w).map_or(0, |b| 1 + b.ladder.rung as usize)
    }

    /// Time of the last change, 0 when there is none.
    pub fn last(&self, w: &str) -> f64 {
        self.words.get(w).and_then(|b| b.moves.last()).map_or(0.0, |m| m.entry.at)
    }

    /// What moved this word, newest first. The text is the character that was written, or "".
    /// A side that is switched off is left out.
    pub fn history(&self, w: &str, sides: Sides) -> Vec<(String, Move)> {
        let mut out: Vec<(String, Move)> = vec![];
        for (i, m) in self.words.get(w).map(|b| b.moves.as_slice()).unwrap_or_default().iter().enumerate() {
            match m.change {
                // With the tone rung off, a first result about the tone shows that the word was met.
                Change::Tone(_) if !sides.tone && i > 0 => {}
                Change::Tone(_) if !sides.tone => out.push((String::new(), Move { change: Change::Same, ..m.clone() })),
                _ => out.push((String::new(), m.clone())),
            }
        }
        if sides.hand {
            let han: BTreeSet<String> = w.chars().filter(|c| is_han(*c)).map(String::from).collect();
            for c in han {
                out.extend(self.hand.get(&c).into_iter().flatten().map(|m| (c.clone(), m.clone())));
            }
        }
        out.sort_by(|a, b| a.1.entry.at.total_cmp(&b.1.entry.at));
        out.reverse();
        out
    }

    pub fn keep(&self) -> Kept {
        let only = |l: &[Move]| l.iter().map(|m| m.entry.clone()).collect::<Vec<_>>();
        let word = |(w, b): (&String, &Book)| (w.clone(), KeptWord { ladder: self.ladder(w), moves: only(&b.moves) });
        Kept { words: self.words.iter().map(word).collect(), hand: self.hand.iter().map(|(c, l)| (c.clone(), only(l))).collect() }
    }
}

/// The two rungs beside the ladder that the learner can switch on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sides {
    pub tone: bool,
    pub hand: bool,
}

/// Made-up results, so that a learner without results can see what the ladders show.
/// The newest comes last.
pub fn example(env: &Env, since: f64) -> Books {
    use Skill::*;
    const PLAN: [&[(Skill, bool)]; 8] = [
        &[(Recognise, true), (Recall, true), (Tone, true), (Produce, true)],
        &[(Recognise, true), (Recall, true), (Tone, true), (Write, true)],
        &[(Listen, true), (Recall, true), (Recall, false)],
        &[(Recognise, true)],
        &[(Listen, false)],
        &[(Recognise, true), (Type, true)],
        &[(Listen, true), (Tone, false)],
        &[(Recognise, false), (Recognise, true)],
    ];
    let by = |s: Skill| match s {
        Recognise => "matching-columns",
        Listen => "listen-and-pick",
        Recall => "typed-answer-recall",
        Type => "keyboard-trainer",
        Produce => "word-bank-sentence",
        Tone => "tone-id-drill",
        _ => "write-from-memory",
    };
    let mut b = Books::default();
    // Words from different parts of the list, the easy ones first.
    let mut easy: Vec<&Word> = env.words.iter().filter(|w| w.level == 1).collect();
    if easy.len() < PLAN.len() {
        easy = env.words.iter().collect();
    }
    let gap = (easy.len() / PLAN.len()).max(1);
    for (n, plan) in PLAN.iter().enumerate() {
        let Some(w) = easy.get(n * gap) else { break };
        for (i, (skill, right)) in plan.iter().enumerate() {
            let days = (plan.len() - i) as f64 + 0.1 * n as f64;
            let e = Entry { at: since - days * 86_400_000.0, by: by(*skill).into(), skill: Some(*skill), right: *right };
            b.answer(&w.w, e);
        }
    }
    b
}

impl Books {
    /// One result for a whole word, handwriting included.
    pub fn answer(&mut self, w: &str, e: Entry) -> Change {
        if e.skill != Some(Skill::Write) {
            return self.word(w, e);
        }
        let before = self.by_hand(w);
        for c in w.chars().filter(|c| is_han(*c)) {
            self.write(&c.to_string(), e.clone());
        }
        let right = self.by_hand(w);
        let met = self.word(w, e);
        if before == right { met } else { Change::Writing(right) }
    }
}
