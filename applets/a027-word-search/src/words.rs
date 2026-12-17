//! Which words are worth mixing up, and which can be hidden in the square.

use crate::grid::Card;
use ts_kit::lang::script::is_han;
use ts_kit::prelude::*;

/// Words to put in order in one round, and how many of them have only two characters.
pub const ORDER: usize = 8;
const SHORT: usize = 3;
/// Words in one square.
pub const SEARCH: usize = 6;

/// Two characters that are a word the other way round too, although the dictionary here does
/// not have that word. 歡喜, 奶牛, 班上 and 手洗 would be refused without a good reason.
const TURNED: [&str; 4] = ["喜歡", "牛奶", "上班", "洗手"];

fn chars(w: &str) -> Vec<char> {
    w.chars().collect()
}

/// Every other order of the characters of a word.
fn orders(w: &[char]) -> Vec<String> {
    if w.len() < 2 {
        return vec![w.iter().collect()];
    }
    let mut out = Vec::new();
    for i in 0..w.len() {
        let mut rest = w.to_vec();
        let c = rest.remove(i);
        out.extend(orders(&rest).into_iter().map(|r| format!("{c}{r}")));
    }
    out
}

/// The characters have one right order and at least one wrong one.
pub fn can_mix(env: &Env, w: &Word) -> bool {
    let c = chars(&w.w);
    (2..=5).contains(&c.len())
        && c.iter().all(|x| is_han(*x))
        && c.iter().any(|x| *x != c[0])
        && !TURNED.contains(&w.w.as_str())
        && !orders(&c).iter().any(|o| *o != w.w && env.lex.contains(o))
}

/// Short enough for the square, and with no shorter word inside it: 電影院 holds 電影, which
/// would be a word in the square that nobody asked for.
pub fn can_hide(env: &Env, w: &Word) -> bool {
    let c = chars(&w.w);
    let holds = (2..c.len()).any(|n| c.windows(n).any(|x| env.lex.contains(&x.iter().collect::<String>())));
    (2..=4).contains(&c.len()) && c.iter().all(|x| is_han(*x)) && !holds
}

/// Words of the dictionary that are not in the learner's list. Phrases are left out.
fn spare(env: &Env) -> Vec<Word> {
    env.lex
        .iter()
        .filter(|e| env.word(&e.w).is_none() && e.pos.as_deref().is_some_and(|p| p != "phrase") && e.w.chars().count() > 1)
        .filter_map(|e| {
            let syl = ts_kit::lang::syllable::parse_zhuyin(&e.zy)?;
            Some(Word {
                id: e.w.clone(),
                w: e.w.clone(),
                syl,
                zy: e.zy.clone(),
                py: e.py.clone(),
                en: e.en.clone(),
                level: 1,
                ..Word::default()
            })
        })
        .collect()
}

/// The learner's words that fit, and words of the dictionary when there are too few.
fn pool<M: 'static>(cx: &mut Cx<M>, n: usize, fits: impl Fn(&Word) -> bool) -> Vec<Word> {
    let mut out = pick::words(cx, n, &fits);
    if out.len() < n {
        let mut more: Vec<Word> = spare(&cx.env).into_iter().filter(|w| fits(w)).collect();
        cx.rng.shuffle(&mut more);
        out.extend(more.into_iter().take(n - out.len()));
    }
    out
}

/// Words to put in order, short ones first.
pub fn to_order<M: 'static>(cx: &mut Cx<M>) -> Vec<Card> {
    let env = cx.env.clone();
    let mut out = pool(cx, SHORT, |w| can_mix(&env, w) && w.w.chars().count() == 2);
    out.extend(pool(cx, ORDER - SHORT, |w| can_mix(&env, w) && w.w.chars().count() > 2));
    out.sort_by_key(|w| w.w.chars().count());
    out.iter().map(Card::new).collect()
}

/// Words to hide in one square: two of three or more characters, the others of two. No two
/// have the same meaning, and none is a part of another.
pub fn to_hide<M: 'static>(cx: &mut Cx<M>) -> Vec<Card> {
    let env = cx.env.clone();
    let mut from = pool(cx, 4, |w| can_hide(&env, w) && w.w.chars().count() > 2);
    from.truncate(4);
    let long = from.len().min(2);
    let short = pool(cx, 16, |w| can_hide(&env, w) && w.w.chars().count() == 2);
    let mut out: Vec<Word> = Vec::new();
    let mut add = |from: Vec<Word>, up_to: usize| {
        for w in from {
            let apart = |o: &Word| !o.w.contains(&w.w) && !w.w.contains(&o.w) && !pick::same_meaning(&o.en, &w.en);
            if out.len() < up_to && out.iter().all(apart) {
                out.push(w);
            }
        }
    };
    add(from, long);
    add(short, SEARCH);
    cx.rng.shuffle(&mut out);
    out.iter().map(Card::new).collect()
}

/// Characters to fill the square with: they come from the same list, so nothing looks out of place.
pub fn filler(env: &Env) -> Vec<char> {
    let all: BTreeSet<char> = env.words.iter().filter(|w| can_hide(env, w)).flat_map(|w| w.w.chars()).collect();
    if all.len() >= 40 {
        return all.into_iter().collect();
    }
    let more = spare(env).into_iter().filter(|w| can_hide(env, w)).flat_map(|w| chars(&w.w));
    all.iter().copied().chain(more).collect::<BTreeSet<char>>().into_iter().collect()
}
