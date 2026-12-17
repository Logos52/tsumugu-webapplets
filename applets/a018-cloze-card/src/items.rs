//! What is left out of which sentence, and the words that are offered for it.

use std::collections::BTreeSet;
use ts_kit::lang::script::is_han;
use ts_kit::lang::syllable::parse_any;
use ts_kit::packs::Sentence;
use ts_kit::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cover {
    #[default]
    Word,
    Character,
}

/// One blank, with everything that belongs to it on the screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub sentence: String,
    /// Which word of the sentence.
    pub at: usize,
    /// Which character of the word is missing. `None` when the whole word is.
    pub gap: Option<usize>,
    pub options: Vec<String>,
    /// The learner's answer.
    pub given: Option<String>,
    /// The sound was shown.
    pub hint: bool,
}

impl Item {
    /// The name of the blank in a round: `s003-4`, or `s003-4-1` for one character.
    pub fn id(&self) -> String {
        match self.gap {
            None => format!("{}-{}", self.sentence, self.at),
            Some(g) => format!("{}-{}-{g}", self.sentence, self.at),
        }
    }
    pub fn read(id: &str) -> Option<Item> {
        let mut part = id.split('-');
        let sentence = part.next()?.to_string();
        let at = part.next()?.parse().ok()?;
        let gap = match part.next() {
            Some(g) => Some(g.parse().ok()?),
            None => None,
        };
        Some(Item { sentence, at, gap, ..Item::default() })
    }
    /// The missing part of the word `w`.
    pub fn part(&self, w: &str) -> String {
        match self.gap {
            None => w.to_string(),
            Some(g) => w.chars().skip(g).take(1).collect(),
        }
    }
    /// True when the pack still has this blank.
    pub fn exists(&self, all: &[Sentence]) -> bool {
        let Some(s) = all.iter().find(|s| s.id == self.sentence) else { return false };
        s.blank.contains(&self.at) && s.t.get(self.at).is_some_and(|t| self.gap.is_none_or(|g| g < t.w.chars().count()))
    }
}

/// Every blank the pack allows. One character is left out only of words with several.
pub fn possible(env: &Env, all: &[Sentence], cover: Cover) -> Vec<Item> {
    let mut out = Vec::new();
    for s in all {
        for &at in &s.blank {
            let Some(t) = s.t.get(at).filter(|t| !env.lex.syllables(t).is_empty()) else { continue };
            let one = Item { sentence: s.id.clone(), at, ..Item::default() };
            let n = t.w.chars().count();
            match cover {
                Cover::Word => out.push(one),
                Cover::Character if n > 1 => {
                    let seen = |g: usize| t.w.chars().filter(|c| Some(*c) == t.w.chars().nth(g)).count() > 1;
                    out.extend((0..n).filter(|g| !seen(*g)).map(|g| Item { gap: Some(g), ..one.clone() }));
                }
                Cover::Character => {}
            }
        }
    }
    out
}

/// The blanks for a round. Words that went badly come first, then new ones from easy to
/// hard, with the learner's own words a little earlier. No sentence and no word comes twice.
pub fn candidates(cx: &mut Cx<crate::Msg>, all: &[Sentence], cover: Cover, n: usize) -> Vec<String> {
    let env = cx.env.clone();
    let past = pick::record(&cx.store, env.meta.slug);
    let mut list: Vec<(i32, f64, u8, String, Item)> = possible(&env, all, cover)
        .into_iter()
        .filter_map(|i| {
            let s = all.iter().find(|s| s.id == i.sentence)?;
            let w = s.t[i.at].w.clone();
            let score = past.get(&w).copied();
            let rank = score.map_or(0, |s| if s < 0 { s } else { 1 + s });
            let own = if env.word(&w).is_some() { 0.6 } else { 0.0 };
            Some((rank, f64::from(s.level) + cx.rng.f64() * 1.6 - own, s.level, w, i))
        })
        .collect();
    list.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let (mut sentences, mut words) = (BTreeSet::new(), BTreeSet::new());
    let mut out: Vec<(u8, Item)> = Vec::new();
    for (_, _, level, w, i) in list {
        if out.len() < n && !sentences.contains(&i.sentence) && !words.contains(&w) {
            sentences.insert(i.sentence.clone());
            words.insert(w);
            out.push((level, i));
        }
    }
    out.sort_by_key(|(level, _)| *level);
    out.into_iter().map(|(_, i)| i.id()).collect()
}

/// Words that are right in a blank although the pack's `keys` do not list them: the id of the
/// sentence, the missing word, and the other one.
const ALSO: &[(&str, &str, &str)] =
    &[("s051", "很", "好"), ("s124", "一", "才"), ("s166", "一", "才"), ("s168", "過", "做"), ("s187", "剛", "才")];

/// Words that the pack gives for the English sentence or for the noun, but that are wrong in
/// this blank.
const NOT_HERE: &[(&str, &str, &str)] =
    &[("s022", "杯", "瓶"), ("s097", "雙", "隻"), ("s142", "能", "可以"), ("s148", "個", "塊"), ("s190", "告訴", "跟")];

/// Other words that are right in place of the missing one.
pub fn also_right(env: &Env, s: &Sentence, at: usize) -> Vec<String> {
    let t = &s.t[at];
    let w = &t.w;
    let beside = |k: Option<usize>| k.and_then(|k| s.t.get(k)).map_or("", |t| t.w.as_str());
    let near = [beside(at.checked_sub(1)), beside(Some(at + 1))];
    let listed = |list: &[(&str, &str, &str)], o: &str| list.iter().any(|(id, a, b)| *id == s.id && a == w && *b == o);
    let mut out: Vec<String> = s
        .keys
        .iter()
        .filter(|k| k.contains(w))
        .flatten()
        // Some entries stand for the missing word together with the one beside it.
        .filter(|o| *o != w && !near.iter().any(|n| !n.is_empty() && o.contains(n)) && !listed(NOT_HERE, o))
        .cloned()
        .collect();
    out.extend(ALSO.iter().filter(|(id, a, _)| *id == s.id && a == w).map(|(_, _, b)| b.to_string()));
    // A noun can have several measure words.
    if t.r == Some(Role::Measure) {
        let nouns = s.t[at + 1..].iter().filter_map(|n| env.lex.get(&n.w)).filter(|e| e.mw.contains(w));
        out.extend(nouns.flat_map(|e| e.mw.clone()).filter(|m| m != w && !listed(NOT_HERE, m)));
    }
    out
}

/// True when `o` could be taken for right in the blank, so it must not be offered as a wrong
/// answer.
pub fn could_fit(env: &Env, s: &Sentence, at: usize, gap: Option<usize>, o: &str) -> bool {
    let t = &s.t[at];
    let whole = full_word(o, gap, &t.w);
    if whole == t.w || also_right(env, s, at).contains(&whole) {
        return true;
    }
    // "I used to want" and "I was going to" are too near to each other.
    if t.w == "本來" && whole == "以前" {
        return true;
    }
    let (a, b) = (env.gloss(&Tok::new(&whole)), env.gloss(t));
    !a.is_empty() && !b.is_empty() && pick::same_meaning(&a, &b)
}

/// The word with `part` in its blank.
pub fn full_word(part: &str, gap: Option<usize>, w: &str) -> String {
    match gap {
        None => part.to_string(),
        Some(g) => w.chars().enumerate().map(|(i, c)| if i == g { part.to_string() } else { c.to_string() }).collect(),
    }
}

/// Four options with the right one among them: tempting words that the sentence brings along,
/// and words that sound alike.
pub fn options(rng: &mut Rng, env: &Env, s: &Sentence, at: usize, gap: Option<usize>) -> Vec<String> {
    let t = &s.t[at];
    let item = Item { gap, ..Item::default() };
    let answer = item.part(&t.w);
    let syl = env.lex.syllables(t);
    let entry = env.lex.get(&answer);
    let word = Word {
        w: answer.clone(),
        syl: if gap.is_none() { syl } else { gap.and_then(|g| syl.get(g).cloned()).into_iter().collect() },
        en: entry.map(|e| e.en.clone()).unwrap_or_default(),
        ..Word::default()
    };
    let n = answer.chars().count();
    let kind = |w: &str| env.lex.get(w).and_then(|e| e.pos.clone());
    let fits = |o: &str, have: &[String]| {
        let same = |h: &String| *h == o || pick::same_meaning(&env.gloss(&Tok::new(h)), &env.gloss(&Tok::new(o)));
        !could_fit(env, s, at, gap, o) && !have.iter().any(same)
    };
    let mut wrong: Vec<String> = Vec::new();
    // A word of another length or kind is easy to rule out, so it only fills up. For one
    // character of a word, characters that sound alike come first.
    let grammar = |w: &str| kind(w).is_some_and(|k| !matches!(k.as_str(), "noun" | "verb" | "adjective" | "time" | "place"));
    let alike = |e: &str| kind(e) == kind(&answer) || grammar(e) && grammar(&answer) || answer.chars().any(|c| e.contains(c));
    let like = |e: &str| gap.is_none() && alike(e);
    let (good, rest): (Vec<&String>, Vec<&String>) =
        s.extra.iter().filter(|e| gap.is_none() || e.chars().count() == 1).partition(|e| like(e));
    for e in good {
        if wrong.len() < 2 && fits(e, &wrong) {
            wrong.push(e.clone());
        }
    }
    for c in pick::confusable(rng, env, &word, 12) {
        if wrong.len() < 3 && c.w.chars().count() == n && fits(&c.w, &wrong) {
            wrong.push(c.w);
        }
    }
    for e in rest {
        if wrong.len() < 3 && fits(e, &wrong) {
            wrong.push(e.clone());
        }
    }
    pick::mix(rng, answer, wrong).0
}

/// Words and characters of the dictionary with the sound that was typed in zhuyin or pinyin.
pub fn suggest(env: &Env, typed: &str) -> Vec<String> {
    const MOST: usize = 10;
    let Some((_, want)) = parse_any(typed) else { return vec![] };
    let same = |a: &[Syl]| a.len() == want.len() && a.iter().zip(&want).all(|(x, y)| x.same_sound(y));
    let (mut out, mut inside): (Vec<String>, Vec<String>) = (vec![], vec![]);
    for e in env.lex.iter() {
        let syl = env.lex.syllables(&Tok::new(&e.w));
        if same(&syl) && e.w.chars().all(is_han) {
            out.push(e.w.clone());
        } else if want.len() == 1 && syl.len() == e.w.chars().count() {
            inside.extend(e.w.chars().zip(&syl).filter(|(_, s)| same(std::slice::from_ref(s))).map(|(c, _)| c.to_string()));
        }
    }
    for c in inside {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out.truncate(MOST);
    out
}

/// True when two words are written differently and sound the same.
pub fn same_sound(env: &Env, a: &str, b: &str) -> bool {
    let (x, y) = (env.lex.syllables(&Tok::new(a)), env.lex.syllables(&Tok::new(b)));
    a != b && !x.is_empty() && x.len() == y.len() && x.iter().zip(&y).all(|(x, y)| x.same_sound(y))
}
