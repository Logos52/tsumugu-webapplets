//! Which characters are on the wall, and what the results say about each of them.

use std::collections::{BTreeMap, BTreeSet};
use ts_core::time;
use ts_kit::lang::script::is_han;
use ts_kit::packs::WritingPack;
use ts_kit::prelude::*;

/// Results kept for each character after they have left the log.
pub const KEEP: usize = 12;

/// The three things a learner can do with a character, from easy to hard.
pub const STEPS: [Skill; 3] = [Skill::Trace, Skill::Copy, Skill::Write];

/// What a learner does in each step.
pub const NAMES: [&str; 3] = ["Trace it", "Copy it", "Write it from memory"];

/// Where one step of a character stands. The newest result decides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Can {
    #[default]
    Untried,
    NotYet,
    Yes,
}

/// One result for a character.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub at: f64,
    /// 0 trace, 1 copy, 2 from memory.
    pub step: usize,
    pub right: bool,
    /// Slug of the applet.
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorType>,
}

/// Results by character, oldest first.
pub type Records = BTreeMap<String, Vec<Entry>>;

/// One character with its reading and meaning.
#[derive(Clone, Debug, PartialEq)]
pub struct Sign {
    pub c: String,
    pub syl: Vec<Syl>,
    pub en: String,
    /// The word of the learner's list that the meaning belongs to, when it is longer.
    pub word: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Head {
    /// Only a citation.
    Lesson(LessonRef),
    Name(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub head: Head,
    /// Places in [`Wall::signs`].
    pub signs: Vec<usize>,
}

pub struct Wall {
    pub signs: Vec<Sign>,
    pub groups: Vec<Group>,
    by_char: BTreeMap<String, usize>,
}

impl Wall {
    /// The practice set. When the learner brings a list of their own, its characters are the
    /// practice set, in groups by lesson where the list names lessons. Characters that have
    /// results but belong to neither come last.
    pub fn new(env: &Env, records: &Records) -> Result<Wall, Fault> {
        let pack: WritingPack = env.pack("writing")?;
        let strokes: String = env.pack("strokes/index")?;
        let mut known: BTreeMap<String, Sign> = BTreeMap::new();
        for e in &pack.chars {
            let syl = ts_kit::lang::syllable::parse_zhuyin(&e.zy).unwrap_or_default();
            known.insert(e.w.clone(), Sign { c: e.w.clone(), syl, en: e.en.clone(), word: None });
        }
        if known.is_empty() {
            return Err(Fault::pack("writing", "it has no characters"));
        }
        let mut wall = Wall { signs: vec![], groups: vec![], by_char: BTreeMap::new() };
        if env.config.vocab.is_some() {
            let mut by_lesson: BTreeMap<Option<LessonRef>, BTreeSet<String>> = BTreeMap::new();
            for w in &env.words {
                let han: Vec<char> = w.w.chars().collect();
                let lone = han.iter().filter(|c| is_han(**c)).count() == 1;
                for (i, c) in han.iter().enumerate().filter(|(_, c)| is_han(**c)) {
                    let c = c.to_string();
                    if !known.contains_key(&c) && !strokes.contains(&c) {
                        continue;
                    }
                    by_lesson.entry(w.lesson).or_default().insert(c.clone());
                    // A meaning of the character itself goes before one of a word it is in.
                    if lone || !known.contains_key(&c) {
                        let syl = if w.syl.len() == han.len() { vec![w.syl[i].clone()] } else { vec![] };
                        let word = (!lone).then(|| w.w.clone());
                        known.insert(c.clone(), Sign { c, syl, en: w.en.clone(), word });
                    }
                }
            }
            // The characters without a lesson come after the lessons.
            let rest = by_lesson.remove(&None);
            let named = !by_lesson.is_empty();
            for (l, chars) in by_lesson {
                let Some(l) = l else { continue };
                wall.add(Head::Lesson(l), chars, &known);
            }
            wall.add(
                Head::Name(if named { "Characters without a lesson" } else { "Characters of your words" }),
                rest.unwrap_or_default(),
                &known,
            );
        } else {
            wall.add(Head::Name("Practice set"), pack.chars.iter().map(|e| e.w.clone()), &known);
        }
        let more: Vec<String> = records.keys().filter(|c| !wall.by_char.contains_key(*c)).cloned().collect();
        for c in &more {
            if !known.contains_key(c)
                && let Some(e) = env.lex.get(c)
            {
                let syl = ts_kit::lang::syllable::parse_zhuyin(&e.zy).unwrap_or_default();
                known.insert(c.clone(), Sign { c: c.clone(), syl, en: e.en.clone(), word: None });
            }
        }
        wall.add(Head::Name("Other characters you have written"), more, &known);
        Ok(wall)
    }

    fn add(&mut self, head: Head, chars: impl IntoIterator<Item = String>, known: &BTreeMap<String, Sign>) {
        let mut signs = vec![];
        for c in chars {
            let Some(s) = known.get(&c) else { continue };
            let i = *self.by_char.entry(c).or_insert_with(|| {
                self.signs.push(s.clone());
                self.signs.len() - 1
            });
            signs.push(i);
        }
        if !signs.is_empty() {
            self.groups.push(Group { head, signs });
        }
    }

    pub fn find(&self, c: &str) -> Option<&Sign> {
        self.by_char.get(c).map(|i| &self.signs[*i])
    }
}

/// Reads the results: the saved ones that are older than the log, and those of the log.
/// Only results for a single character count.
pub fn read(log: &[AppletResult], kept: &Records) -> Records {
    let first = log.iter().find_map(|r| time::from_iso(&r.at)).unwrap_or(f64::INFINITY);
    let mut out = Records::new();
    for (c, list) in kept {
        let old: Vec<Entry> = list.iter().filter(|e| e.at < first && e.step < STEPS.len()).cloned().collect();
        if !old.is_empty() {
            out.insert(c.clone(), old);
        }
    }
    for r in log {
        let (Some(c), Some(right), Some(at)) = (r.note("word"), r.correct, time::from_iso(&r.at)) else { continue };
        let Some(step) = r.skill().and_then(|s| STEPS.iter().position(|x| *x == s)) else { continue };
        let mut one = c.chars();
        if matches!((one.next(), one.next()), (Some(x), None) if is_han(x)) {
            out.entry(c.to_string()).or_default().push(Entry { at, step, right, by: r.applet.clone(), error: r.error_type });
        }
    }
    out
}

/// What to save: the newest results of each character, and always the last one of each step,
/// because it decides where the step stands.
pub fn keep(r: &Records) -> Records {
    let short = |l: &Vec<Entry>| {
        let from = l.len().saturating_sub(KEEP);
        let last = |i: usize| !l[i + 1..].iter().any(|e| e.step == l[i].step);
        (0..l.len()).filter(|i| *i >= from || last(*i)).map(|i| l[i].clone()).collect()
    };
    r.iter().map(|(c, l)| (c.clone(), short(l))).collect()
}

/// Where the three steps of a character stand.
pub fn can(list: &[Entry]) -> [Can; 3] {
    std::array::from_fn(|s| match list.iter().rev().find(|e| e.step == s) {
        None => Can::Untried,
        Some(e) if e.right => Can::Yes,
        Some(_) => Can::NotYet,
    })
}

/// How many of the steps are done.
pub fn done(list: &[Entry]) -> usize {
    can(list).iter().filter(|c| **c == Can::Yes).count()
}

/// Made-up results, so that a learner without results can see what the wall shows.
pub fn example(wall: &Wall, since: f64) -> Records {
    const PLAN: [&[(usize, bool)]; 9] = [
        &[(0, true), (1, true), (2, false), (2, true)],
        &[(0, true), (1, true), (2, true)],
        &[(0, true), (1, true)],
        &[(0, true), (1, true), (2, false)],
        &[(0, false), (0, true)],
        &[(0, true), (1, true), (2, true)],
        &[(0, true), (1, false)],
        &[(0, true), (1, true)],
        &[(0, false)],
    ];
    let mut out = Records::new();
    for (n, (s, plan)) in wall.signs.iter().zip(PLAN).enumerate() {
        let list = plan.iter().enumerate().map(|(i, (step, right))| {
            let days = (plan.len() - i) as f64 + 0.1 * n as f64;
            let by = ["guided-tracing", "copy-beside-model", "write-from-memory"][*step];
            let error = (!right).then_some(ErrorType::Shape);
            Entry { at: since - days * 86_400_000.0, step: *step, right: *right, by: by.into(), error }
        });
        out.insert(s.c.clone(), list.collect());
    }
    out
}
