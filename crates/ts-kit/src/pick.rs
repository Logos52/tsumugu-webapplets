//! Choosing what comes up: words for a session, and answers that are easy to mix up.

use std::collections::BTreeMap;
use ts_core::prelude::*;

/// How a word went in this applet so far: right answers minus twice the wrong ones, over the
/// last answers. Words that were never asked are not in the map.
pub fn record(store: &Store, applet: &str) -> BTreeMap<String, i32> {
    let mut out: BTreeMap<String, Vec<bool>> = BTreeMap::new();
    for r in store.log().iter().filter(|r| r.applet == applet) {
        if let (Some(c), Some(w)) = (r.correct, r.note("word")) {
            out.entry(w.to_string()).or_default().push(c);
        }
    }
    out.into_iter().map(|(w, v)| (w, v.iter().rev().take(5).map(|c| if *c { 1 } else { -2 }).sum())).collect()
}

/// Words for a session of `n`. Words that went badly in this applet come first, then new
/// ones from easy to hard, then the ones that went well. The order in the session is mixed.
pub fn words<M: 'static>(cx: &mut Cx<M>, n: usize, fits: impl Fn(&Word) -> bool) -> Vec<Word> {
    let past = record(&cx.store, cx.env.meta.slug);
    let env = cx.env.clone();
    let mut all: Vec<(i32, u8, u64, &Word)> = env
        .words
        .iter()
        .filter(|w| fits(w))
        .map(|w| {
            let (rank, level) = match past.get(&w.w) {
                Some(s) if *s < 0 => (*s, 0),
                None => (0, w.level),
                Some(s) => (1 + s, 0),
            };
            (rank, level, cx.rng.next_u64(), w)
        })
        .collect();
    all.sort_by_key(|(a, b, c, _)| (*a, *b, *c));
    let mut out: Vec<Word> = all.into_iter().take(n).map(|(_, _, _, w)| w.clone()).collect();
    cx.rng.shuffle(&mut out);
    out
}

/// How much two words sound alike, 0 to 1: the same syllables with other tones are closest.
pub fn sounds_alike(a: &[Syl], b: &[Syl]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let one = |x: &Syl, y: &Syl| {
        let mut s = 0.0;
        if x.base == y.base {
            s += 0.7;
        } else if !x.initial().is_empty() && x.initial() == y.initial() {
            s += 0.3;
        } else if x.final_() == y.final_() {
            s += 0.25;
        }
        if x.tone == y.tone { s + 0.3 } else { s }
    };
    a.iter().zip(b).map(|(x, y)| one(x, y)).sum::<f32>() / a.len() as f32
}

/// True when the two words share a tone or an initial in the same place.
pub fn shares_tone_or_initial(a: &[Syl], b: &[Syl]) -> bool {
    a.iter().zip(b).any(|(x, y)| x.tone == y.tone || (!x.initial().is_empty() && x.initial() == y.initial()))
}

/// Where wrong answers come from: the learner's list, and the dictionary when the list is
/// too short to choose from.
fn pool(env: &Env) -> Vec<Word> {
    let mut all = env.words.clone();
    if all.len() < 12 {
        let more: Vec<Word> = env
            .lex
            .iter()
            .filter(|e| env.word(&e.w).is_none())
            .filter_map(|e| {
                let syl = ts_lang::syllable::parse_zhuyin(&e.zy)?;
                let (zy, py, pos) = (e.zy.clone(), e.py.clone(), e.pos.clone().unwrap_or_default());
                Some(Word { id: e.w.clone(), w: e.w.clone(), syl, zy, py, en: e.en.clone(), pos, level: 1, ..Word::default() })
            })
            .collect();
        all.extend(more);
    }
    all
}

/// Wrong answers for `w` that sound close to it. Words that share its tone or initial come
/// first, the closest ones with some chance. None has the same sound, the same characters or
/// the same meaning.
pub fn confusable(rng: &mut Rng, env: &Env, w: &Word, n: usize) -> Vec<Word> {
    let pool = pool(env);
    let mut all: Vec<(bool, f32, &Word)> = pool
        .iter()
        .filter(|o| o.w != w.w && o.syl != w.syl && !same_meaning(&o.en, &w.en))
        .map(|o| {
            let close = o.syl.len() == w.syl.len() && shares_tone_or_initial(&w.syl, &o.syl);
            (close, sounds_alike(&w.syl, &o.syl) + rng.f64() as f32 * 0.12, o)
        })
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
    distinct(all.into_iter().map(|(_, _, o)| o), n)
}

/// Wrong answers for `w` by meaning: the same kind of word first, never the same meaning.
pub fn others(rng: &mut Rng, env: &Env, w: &Word, n: usize) -> Vec<Word> {
    let pool = pool(env);
    let mut all: Vec<(f32, &Word)> = pool
        .iter()
        .filter(|o| o.w != w.w && !same_meaning(&o.en, &w.en))
        .map(|o| {
            let topic = o.tags.iter().filter(|t| !t.starts_with("level-") && w.has_tag(t)).count().min(2) as f32;
            let kind = f32::from(u8::from(o.pos == w.pos));
            (kind + topic * 0.5 + rng.f64() as f32 * 1.2, o)
        })
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    distinct(all.into_iter().map(|(_, o)| o), n)
}

fn distinct<'a>(from: impl Iterator<Item = &'a Word>, n: usize) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    for o in from {
        if out.len() == n {
            break;
        }
        if out.iter().all(|x| x.w != o.w && x.syl != o.syl && !same_meaning(&x.en, &o.en)) {
            out.push(o.clone());
        }
    }
    out
}

/// True when two glosses share a whole meaning, for example "to see; to look" and "to look".
pub fn same_meaning(a: &str, b: &str) -> bool {
    let parts = |s: &str| -> Vec<String> {
        let s: String = s.split('(').enumerate().map(|(i, p)| if i == 0 { p } else { p.split_once(')').map_or("", |x| x.1) }).collect();
        s.split([';', ','])
            .map(|p| p.trim().trim_start_matches("to ").trim_start_matches("a ").trim_start_matches("the ").to_lowercase())
            .filter(|p| !p.is_empty())
            .collect()
    };
    let b = parts(b);
    parts(a).iter().any(|p| b.contains(p))
}

/// Mixes the right answer into the wrong ones. Returns the list and where the right one is.
pub fn mix<T>(rng: &mut Rng, right: T, wrong: Vec<T>) -> (Vec<T>, usize) {
    let mut all = wrong;
    rng.shuffle(&mut all);
    let at = rng.below(all.len() + 1);
    all.insert(at, right);
    (all, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ts_lang::syllable::parse_pinyin;

    fn s(p: &str) -> Vec<Syl> {
        parse_pinyin(p).unwrap()
    }

    #[test]
    fn meanings() {
        assert!(same_meaning("to see; to look", "look"));
        assert!(same_meaning("teacher (at a school)", "teacher"));
        assert!(!same_meaning("to buy", "to sell"));
        assert!(!same_meaning("cup", "cupboard"));
    }

    #[test]
    fn sounds() {
        assert!(sounds_alike(&s("mǎi"), &s("mài")) > sounds_alike(&s("mǎi"), &s("mǎo")));
        assert!(sounds_alike(&s("mǎi"), &s("mǎo")) > sounds_alike(&s("mǎi"), &s("tāng")));
        assert!(shares_tone_or_initial(&s("shì"), &s("sù")));
        assert!(!shares_tone_or_initial(&s("mǎ"), &s("tā")));
    }

    #[test]
    fn the_right_answer_is_where_it_says() {
        for seed in 0..50 {
            let (v, at) = mix(&mut Rng::new(seed), 9, vec![1, 2, 3]);
            assert_eq!(v[at], 9);
            assert_eq!(v.len(), 4);
        }
    }
}
