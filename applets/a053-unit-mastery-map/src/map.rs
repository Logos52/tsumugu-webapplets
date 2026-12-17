//! Which skills there are, which results belong to each, and how well each is known.

use std::collections::{BTreeMap, BTreeSet};
use ts_core::time;
use ts_kit::lang::script::is_han;
use ts_kit::packs::{LessonPack, PatternPack};
use ts_kit::prelude::*;
use ts_kit::sched::known::{Level, RECENT, level_from};

/// Answers kept for each skill after they have left the log of results.
pub const KEEP: usize = 20;

pub const LEVELS: [&str; 5] = ["Not tried", "Attempted", "Familiar", "Proficient", "Mastered"];

/// One answer that belongs to a skill.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub at: f64,
    pub right: bool,
    /// It was given after a hint.
    pub hint: bool,
    /// What it was about, "" when it is not known any more.
    pub word: String,
    /// Slug of the applet.
    pub by: String,
}

/// The same with only the time and the result, for saving. 0 wrong, 1 right, 2 and 3 the
/// same after a hint.
type Short = (f64, u8);
pub type Kept = BTreeMap<String, Vec<Short>>;
pub type Answers = BTreeMap<String, Vec<Answer>>;

/// One skill on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Skilled {
    /// Where its answers are found, for example `/recall`, `1-2/recall` or `/pattern:ba`.
    pub key: String,
    pub label: String,
    /// For a sentence pattern: its frame and what it does.
    pub pattern: Option<(String, String)>,
    pub lesson: Option<LessonRef>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Head {
    /// Only a citation, never what the lesson teaches.
    Lesson(LessonRef),
    Name(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub head: Head,
    pub skills: Vec<Skilled>,
}

/// Name of the group for words of the list that name no lesson, while others do.
pub const LOOSE: &str = "Words without a lesson";

pub struct Map {
    pub groups: Vec<Group>,
    /// Some words of the list name no lesson.
    pub loose: bool,
    skills: BTreeSet<String>,
    patterns: BTreeSet<String>,
    /// Lessons that the learner's own list gives for a word, and for each of its characters.
    of_word: BTreeMap<String, BTreeSet<LessonRef>>,
    of_char: BTreeMap<char, BTreeSet<LessonRef>>,
}

fn key(l: Option<LessonRef>, skill: &str) -> String {
    match l {
        Some(l) => format!("{}-{}/{skill}", l.book, l.lesson),
        None => format!("/{skill}"),
    }
}

impl Map {
    pub fn new(env: &Env) -> Result<Map, Fault> {
        let lessons: LessonPack = env.pack("lessons")?;
        let patterns: PatternPack = env.pack("patterns")?;
        if lessons.skills.is_empty() {
            return Err(Fault::pack("lessons", "it has no skills"));
        }
        let mut of_word: BTreeMap<String, BTreeSet<LessonRef>> = BTreeMap::new();
        let mut of_char: BTreeMap<char, BTreeSet<LessonRef>> = BTreeMap::new();
        let mut all = BTreeSet::new();
        for w in &env.words {
            let Some(l) = w.lesson else { continue };
            all.insert(l);
            of_word.entry(w.w.clone()).or_default().insert(l);
            for c in w.w.chars().filter(|c| is_han(*c)) {
                of_char.entry(c).or_default().insert(l);
            }
        }
        let skills_of = |l: Option<LessonRef>, kinds: &[&str]| -> Vec<Skilled> {
            let fits = |s: &&ts_kit::packs::SkillRef| {
                (kinds.is_empty() || kinds.contains(&s.kind.as_str())) && (s.lesson.is_none() || s.lesson == l)
            };
            let one = |s: &ts_kit::packs::SkillRef| Skilled { key: key(l, &s.id), label: s.label.clone(), pattern: None, lesson: l };
            lessons.skills.iter().filter(fits).map(one).collect()
        };
        let patterns_of = |l: Option<LessonRef>| -> Vec<Skilled> {
            let mine = |p: &&ts_kit::packs::Pattern| p.lesson.filter(|x| all.contains(x)) == l;
            let one = |p: &ts_kit::packs::Pattern| Skilled {
                key: format!("/pattern:{}", p.id),
                label: p.name.clone(),
                pattern: Some((p.frame.clone(), p.en.clone())),
                lesson: l,
            };
            patterns.patterns.iter().filter(mine).map(one).collect()
        };
        let mut groups = vec![];
        for l in &all {
            let mut skills = skills_of(Some(*l), &[]);
            skills.extend(patterns_of(Some(*l)));
            groups.push(Group { head: Head::Lesson(*l), skills });
        }
        if all.is_empty() {
            let mut named: BTreeSet<&str> = BTreeSet::new();
            for (name, kinds) in [
                ("Words", &["words", "typing"][..]),
                ("Sound", &["listening", "tones", "speaking"]),
                ("Characters", &["characters", "writing"]),
                ("Texts and sentences", &["reading", "grammar"]),
            ] {
                named.extend(kinds);
                groups.push(Group { head: Head::Name(name), skills: skills_of(None, kinds) });
            }
            let more: Vec<&str> = lessons.skills.iter().map(|s| s.kind.as_str()).filter(|k| !named.contains(k)).collect();
            if !more.is_empty() {
                groups.push(Group { head: Head::Name("Other skills"), skills: skills_of(None, &more) });
            }
        } else {
            groups.push(Group { head: Head::Name(LOOSE), skills: skills_of(None, &[]) });
        }
        groups.push(Group { head: Head::Name("Sentence patterns"), skills: patterns_of(None) });
        groups.retain(|g| !g.skills.is_empty());
        Ok(Map {
            groups,
            loose: env.words.iter().any(|w| w.lesson.is_none()),
            skills: lessons.skills.iter().map(|s| s.id.clone()).collect(),
            patterns: patterns.patterns.iter().map(|p| p.id.clone()).collect(),
            of_word,
            of_char,
        })
    }

    pub fn by_lesson(&self) -> bool {
        !self.of_word.is_empty()
    }
    pub fn find(&self, key: &str) -> Option<&Skilled> {
        self.groups.iter().flat_map(|g| &g.skills).find(|s| s.key == key)
    }

    /// The skills a result belongs to: one of each lesson its word is in, and a pattern.
    fn places(&self, r: &AppletResult) -> Vec<String> {
        let mut out = vec![];
        if let Some(s) = r.note("skill").filter(|s| self.skills.contains(*s)) {
            let word = r.note("word").unwrap_or_default();
            let around = r.note("in").unwrap_or_default();
            let mut lessons = [around, word].iter().find_map(|w| self.of_word.get(*w)).cloned().unwrap_or_default();
            let mut han = word.chars();
            if let (true, Some(c), None) = (lessons.is_empty(), han.next(), han.next()) {
                // A character that was written by itself belongs to the lessons of its words.
                lessons = self.of_char.get(&c).cloned().unwrap_or_default();
            }
            if lessons.is_empty() {
                out.push(key(None, s));
            }
            out.extend(lessons.into_iter().map(|l| key(Some(l), s)));
        }
        if let Some(p) = r.note("pattern").filter(|p| self.patterns.contains(*p)) {
            out.push(format!("/pattern:{p}"));
        }
        out
    }

    /// The answers of every skill, oldest first: the saved ones that are older than the log,
    /// and those of the log.
    pub fn read(&self, log: &[AppletResult], kept: &Kept) -> Answers {
        let first = log.iter().find_map(|r| time::from_iso(&r.at)).unwrap_or(f64::INFINITY);
        let mut out: Answers = BTreeMap::new();
        for (k, list) in kept {
            let old = list.iter().filter(|(at, _)| *at < first);
            let old: Vec<Answer> = old.map(|(at, n)| Answer { at: *at, right: n % 2 == 1, hint: *n > 1, ..Answer::default() }).collect();
            if !old.is_empty() {
                out.insert(k.clone(), old);
            }
        }
        for r in log {
            let (Some(right), Some(at)) = (r.correct, time::from_iso(&r.at)) else { continue };
            let word = r.note("in").or(r.note("word")).unwrap_or_default().to_string();
            for k in self.places(r) {
                let hint = r.hints_used.unwrap_or(0) > 0;
                out.entry(k).or_default().push(Answer { at, right, hint, word: word.clone(), by: r.applet.clone() });
            }
        }
        out
    }
}

pub fn keep(a: &Answers) -> Kept {
    let short = |a: &Answer| (a.at, u8::from(a.right) + 2 * u8::from(a.hint));
    a.iter().map(|(k, l)| (k.clone(), l[l.len().saturating_sub(KEEP)..].iter().map(short).collect())).collect()
}

/// The level that these answers show, oldest first.
pub fn level(a: &[Answer]) -> usize {
    let recent = &a[a.len().saturating_sub(RECENT)..];
    let right: Vec<bool> = recent.iter().map(|a| a.right).collect();
    let hints = recent.iter().filter(|a| a.hint).count() as u32;
    match level_from(&right, hints) {
        Level::NotStarted => 0,
        Level::Attempted => 1,
        Level::Familiar => 2,
        Level::Proficient => 3,
        Level::Mastered => 4,
    }
}

/// Made-up answers, so that a learner without results can see what the map shows.
pub fn example(map: &Map, env: &Env, since: f64) -> Answers {
    // One text for each skill of a group: 1 right, 0 wrong, h right after a hint.
    const PLAN: [&[&str]; 5] = [
        &["0111011111111", "110110111", "10", "1101"],
        &["11011111", "0110", "1"],
        &["101101", "1111", "0111h1", "1h0"],
        &["", "10111"],
        &["", "110111", "", "0", "", "", "1101"],
    ];
    let mut out: Answers = BTreeMap::new();
    let plans: Vec<&str> = if map.by_lesson() { vec![] } else { PLAN.concat() };
    let mut n = 0;
    for (g, group) in map.groups.iter().enumerate().filter(|(_, g)| g.head != Head::Name(LOOSE)) {
        for (i, s) in group.skills.iter().enumerate() {
            let plan = match (plans.is_empty(), s.pattern.is_some()) {
                (_, true) => PLAN[4].get(i).copied().unwrap_or(""),
                (true, _) => PLAN[g % 4].get(i % 5).copied().unwrap_or(""),
                _ => PLAN.get(g).and_then(|p| p.get(i)).copied().unwrap_or(""),
            };
            let words: Vec<&Word> = env.words.iter().filter(|w| w.lesson == s.lesson).collect();
            let many = plan.chars().count();
            for (k, c) in plan.chars().enumerate() {
                n += 5;
                // Two or three answers on each day.
                let days = ((many - k) as f64 / 2.5).ceil();
                let word = words.get(n % words.len().max(1)).map(|w| w.w.clone()).unwrap_or_default();
                let at = since - days * 86_400_000.0 + k as f64 * 60_000.0;
                out.entry(s.key.clone()).or_default().push(Answer {
                    at,
                    right: c != '0',
                    hint: c == 'h',
                    word: if s.pattern.is_some() { String::new() } else { word },
                    by: String::new(),
                });
            }
        }
    }
    out
}
