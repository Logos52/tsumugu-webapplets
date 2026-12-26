use std::cmp::{Ordering, Reverse};
use ts_kit::lang::compare::{Edit, Verdict, compare, diff_words, gloss_match, verdict};
use ts_kit::lang::syllable::{Script, parse_pinyin_like, parse_zhuyin};
use ts_kit::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    #[default]
    Sound,
    Meaning,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Unreadable,
    NoTones,
    Right,
    AsSpoken,
    AlsoSaid,
    Wrong(ErrorType),
}

pub fn read(text: &str, want: &[Syl]) -> Option<(Script, Vec<Syl>)> {
    let zhuyin = || parse_zhuyin(text).map(|s| (Script::Zhuyin, s));
    parse_pinyin_like(text, want).map(|s| (Script::Pinyin, s)).or_else(zhuyin)
}

pub fn judge(ask: Ask, w: &Word, text: &str) -> Outcome {
    if ask == Ask::Meaning {
        return if gloss_match(text, &w.en) || also(&w.w).is_some_and(|more| gloss_match(text, more)) {
            Outcome::Right
        } else {
            Outcome::Wrong(ErrorType::Meaning)
        };
    }
    let Some((script, got)) = read(text, &w.syl) else { return Outcome::Unreadable };
    let toneless = |s: &[Syl]| s.iter().all(|s| s.tone == 5);
    if script == Script::Pinyin && toneless(&got) && !toneless(&w.syl) && !text.contains(['0', '5']) {
        return Outcome::NoTones;
    }
    match verdict(&compare(&w.syl, &got)) {
        Verdict::Correct => Outcome::Right,
        Verdict::ToneOnly if got == spoken(w) => Outcome::AsSpoken,
        Verdict::ToneOnly if !tone::is_wrong(w, &got) => Outcome::AlsoSaid,
        Verdict::ToneOnly => Outcome::Wrong(ErrorType::Tone),
        Verdict::SyllableWrong => Outcome::Wrong(ErrorType::Syllable),
    }
}

fn also(word: &str) -> Option<&'static str> {
    include_str!("also.txt").lines().find_map(|l| l.split_once('=').filter(|(w, _)| *w == word).map(|(_, more)| more))
}

fn spoken(w: &Word) -> Vec<Syl> {
    let tones = ts_kit::lang::sandhi::apply(&[(w.w.clone(), w.syl.clone())]);
    w.syl.iter().zip(tones).filter_map(|(s, t)| Syl::new(&s.base, t.spoken)).collect()
}

pub fn head(ask: Ask, w: &Word, text: &str) -> &'static str {
    let got = read(text, &w.syl).map(|(_, got)| got).unwrap_or_default();
    let differ = |by: fn(&Syl, &Syl) -> bool| got.iter().zip(&w.syl).filter(|(g, s)| by(g, s)).count();
    match judge(ask, w, text) {
        Outcome::Wrong(ErrorType::Meaning) => "Wrong meaning",
        Outcome::Wrong(ErrorType::Tone) if got.len() == 1 => "Right syllable, wrong tone",
        Outcome::Wrong(ErrorType::Tone) if differ(|g, s| g.tone != s.tone) == 1 => "Right syllables, wrong tone",
        Outcome::Wrong(ErrorType::Tone) => "Right syllables, wrong tones",
        Outcome::Wrong(_) => match got.len().cmp(&w.syl.len()) {
            Ordering::Less => "Too few syllables",
            Ordering::Equal if differ(|g, s| g.base != s.base) == 1 => "Wrong syllable",
            Ordering::Equal => "Wrong syllables",
            Ordering::Greater => "Too many syllables",
        },
        _ => "Right",
    }
}

const EXAMPLES: [(&str, u8); 6] = [("ma", 3), ("da", 4), ("ren", 2), ("hao", 3), ("lai", 2), ("kan", 4)];

pub fn example(word: &[Syl], turn: usize) -> String {
    let (before, from) = EXAMPLES.split_at(turn % EXAMPLES.len());
    let mut all = from.iter().chain(before).filter_map(|(base, tone)| Syl::new(base, *tone));
    match all.find(|e| word.iter().all(|s| s.base != e.base)) {
        Some(s) => format!("Like {}, {} or {}", s.pinyin_number(), s.pinyin(), s.zhuyin()),
        None => "Pinyin or Zhuyin, with tones".into(),
    }
}

const BETWEEN: [char; 7] = [';', ',', '/', '；', '，', '、', '／'];

pub fn meanings(gloss: &str) -> Vec<String> {
    let mut depth = 0;
    let open: String = gloss
        .chars()
        .filter(|c| {
            depth += i32::from(matches!(c, '(' | '（'));
            let out = depth == 0;
            depth -= i32::from(matches!(c, ')' | '）'));
            out
        })
        .collect();
    let split = |s: &str| -> Vec<String> { s.split(BETWEEN).filter(|m| !words(m).is_empty()).map(|m| m.trim().to_string()).collect() };
    let all = split(&open);
    if all.is_empty() { split(gloss) } else { all }
}

struct Said {
    text: String,
    counts: bool,
}

fn words(s: &str) -> Vec<Said> {
    let all: Vec<&str> = s.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).filter(|w| !w.is_empty()).collect();
    let small = |i: usize| {
        let w = all[i].to_lowercase();
        matches!(w.as_str(), "a" | "an" | "the") || (i == 0 && w == "to")
    };
    let only_small = (0..all.len()).all(small);
    (0..all.len()).map(|i| Said { text: all[i].into(), counts: only_small || !small(i) }).collect()
}

struct Near {
    same: usize,
    other: usize,
    want: Vec<String>,
    got: Vec<String>,
}

fn near(meaning: &str, typed: &str) -> Near {
    let (want, typed) = (words(meaning), words(typed));
    let spelled = |g: &Said| want.iter().find(|w| w.counts && gloss_match(&g.text, &w.text)).unwrap_or(g).text.clone();
    let counted: Vec<String> = want.iter().filter(|w| w.counts).map(|w| w.text.clone()).collect();
    let edits = diff_words(&counted, &typed.iter().filter(|w| w.counts).map(spelled).collect::<Vec<_>>());
    let same = edits.iter().filter(|e| matches!(e, Edit::Same(_))).count();
    let (other, mut left, mut got) = (edits.len() - same, want.iter(), Vec::new());
    for e in edits {
        if !matches!(e, Edit::Extra(_)) {
            got.extend(left.by_ref().take_while(|w| !w.counts).map(|w| w.text.clone()));
        }
        match e {
            Edit::Same(g) | Edit::Wrong { got: g, .. } | Edit::Extra(g) => got.push(g),
            Edit::Missing(_) => {}
        }
    }
    got.extend(left.map(|w| w.text.clone()));
    Near { same, other, want: want.iter().map(|w| w.text.clone()).collect(), got }
}

pub fn correction(gloss: &str, typed: &str) -> (Vec<String>, Vec<String>) {
    let all = meanings(gloss);
    let accepted = |t: &str| all.iter().find(|m| gloss_match(t, m)).cloned().or_else(|| gloss_match(t, gloss).then(|| t.to_string()));
    let texts = |s: &str| words(s).into_iter().map(|w| w.text);
    let parts: Vec<(&str, Option<String>)> = typed.split(BETWEEN).map(|t| (t, accepted(t))).collect();
    if parts.iter().any(|(_, m)| m.is_some()) {
        let want = parts.iter().filter_map(|(_, m)| m.as_deref()).flat_map(texts).collect();
        let got = parts.iter().flat_map(|(t, m)| texts(m.as_deref().unwrap_or(t))).collect();
        return (want, got);
    }
    match all.iter().map(|m| near(m, typed)).filter(|n| n.same > 0).min_by_key(|n| (Reverse(n.same), n.other)) {
        Some(n) => (n.want, n.got),
        None => {
            let ((small, want), (_, got)) = (all.first().map_or((vec![], ""), |m| small_words_first(m)), small_words_first(typed));
            let line = |rest: &str| small.iter().map(|w| w.to_string()).chain([rest.to_string()]).collect();
            (line(want), line(got))
        }
    }
}

fn small_words_first(s: &str) -> (Vec<String>, &str) {
    let small: Vec<String> = words(s).into_iter().take_while(|w| !w.counts).map(|w| w.text).collect();
    let rest = small.iter().fold(s, |s, w| s.split_once(w.as_str()).map_or(s, |x| x.1));
    (small, rest.trim())
}
