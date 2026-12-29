use crate::book::listed_as_near;
use std::borrow::Cow;
use std::collections::BTreeMap;
use ts_core::prelude::*;

pub fn record(store: &Store, applet: &str) -> BTreeMap<String, i32> {
    past(store, applet, |r| r.note("word"))
}

pub fn record_of_items(store: &Store, applet: &str) -> BTreeMap<String, i32> {
    past(store, applet, |r| Some(&r.item_id))
}

fn past(store: &Store, applet: &str, of: impl Fn(&AppletResult) -> Option<&str>) -> BTreeMap<String, i32> {
    let mut out: BTreeMap<String, Vec<bool>> = BTreeMap::new();
    for r in store.log().iter().filter(|r| r.applet == applet) {
        if let (Some(c), Some(w)) = (r.correct, of(r)) {
            out.entry(w.to_string()).or_default().push(c);
        }
    }
    out.into_iter().map(|(w, v)| (w, v.iter().rev().take(5).map(|c| if *c { 1 } else { -2 }).sum())).collect()
}

pub fn words<M: 'static>(cx: &mut Cx<M>, n: usize, fits: impl Fn(&Word) -> bool) -> Vec<Word> {
    let env = cx.env.clone();
    let mut out = ranked(&mut cx.rng, &cx.store, env.meta.slug, &env.words, fits);
    out.truncate(n);
    cx.rng.shuffle(&mut out);
    out
}

pub fn ranked(rng: &mut Rng, store: &Store, applet: &str, from: &[Word], fits: impl Fn(&Word) -> bool) -> Vec<Word> {
    let past = record(store, applet);
    let mut all: Vec<(i32, u8, u64, &Word)> = from
        .iter()
        .filter(|w| fits(w))
        .map(|w| {
            let (rank, level) = match past.get(&w.w) {
                Some(s) if *s < 0 => (*s, 0),
                None => (0, w.level),
                Some(s) => (1 + s, 0),
            };
            (rank, level, rng.next_u64(), w)
        })
        .collect();
    all.sort_by_cached_key(|(a, b, c, _)| (*a, *b, *c));
    all.into_iter().map(|(_, _, _, w)| w.clone()).collect()
}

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

pub fn shares_tone_or_initial(a: &[Syl], b: &[Syl]) -> bool {
    a.iter().zip(b).any(|(x, y)| x.tone == y.tone || (!x.initial().is_empty() && x.initial() == y.initial()))
}

const ENOUGH: usize = 12;

fn with_the_dictionary(env: &Env) -> Cow<'_, [Word]> {
    let more = env.lex.iter().filter(|e| env.word(&e.w).is_none()).filter_map(|e| {
        let syl = ts_lang::syllable::parse_zhuyin(&e.zy)?;
        let (zy, py, pos) = (e.zy.clone(), e.py.clone(), e.pos.clone().unwrap_or_default());
        Some(Word { id: e.w.clone(), w: e.w.clone(), syl, zy, py, en: e.en.clone(), pos, level: 1, ..Word::default() })
    });
    env.words.iter().cloned().chain(more).collect()
}

fn best(env: &Env, w: &Word, n: usize, mut rank: impl FnMut(&Word) -> (bool, f32)) -> Vec<Word> {
    let mut from = |pool: &[Word]| {
        let mut all: Vec<((bool, f32), &Word)> = pool.iter().map(|o| (rank(o), o)).collect();
        all.sort_by(|(a, _), (b, _)| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
        distinct(env, w, all.into_iter().map(|(_, o)| o), n)
    };
    let met = env.met_words();
    let own = if met.len() < ENOUGH { vec![] } else { from(&met) };
    if own.len() == n { own } else { from(&with_the_dictionary(env)) }
}

pub fn confusable(rng: &mut Rng, env: &Env, w: &Word, n: usize) -> Vec<Word> {
    best(env, w, n, |o| {
        let close = o.syl.len() == w.syl.len() && shares_tone_or_initial(&w.syl, &o.syl);
        (close, sounds_alike(&w.syl, &o.syl) + rng.f64() as f32 * 0.12)
    })
}

pub fn others(rng: &mut Rng, env: &Env, w: &Word, n: usize) -> Vec<Word> {
    best(env, w, n, |o| {
        let topic = o.tags.iter().filter(|t| !t.starts_with("level-") && w.has_tag(t)).count().min(2) as f32;
        let kind = f32::from(u8::from(o.pos == w.pos));
        (true, kind + topic * 0.5 + rng.f64() as f32 * 1.2)
    })
}

fn distinct<'a>(env: &Env, right: &Word, from: impl Iterator<Item = &'a Word>, n: usize) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    for o in from {
        if out.len() == n {
            break;
        }
        if out.iter().chain([right]).all(|x| x.w != o.w && x.syl != o.syl && !same_meaning(&x.en, &o.en) && !listed_as_near(env, x, o)) {
            out.push(o.clone());
        }
    }
    out
}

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
