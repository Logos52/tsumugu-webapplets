//! Four readings to choose from, which differ in a tone or in a syllable that sounds alike.

use ts_kit::lang::sandhi;
use ts_kit::prelude::*;

pub type Reading = Vec<Syl>;

/// Other readings of words that many learners know from other teaching material. They would be
/// unfair as wrong options.
const ALSO_HEARD: [(&str, &str); 8] = [
    ("星期", "ㄒㄧㄥ ㄑㄧ"),
    ("頭髮", "ㄊㄡˊ ㄈㄚˋ"),
    ("危險", "ㄨㄟ ㄒㄧㄢˇ"),
    ("研究", "ㄧㄢˊ ㄐㄧㄡ"),
    ("休息", "ㄒㄧㄡ ㄒㄧ"),
    ("認識", "ㄖㄣˋ ㄕˊ"),
    ("教", "ㄐㄧㄠˋ"),
    ("教室", "ㄐㄧㄠˋ ㄕˇ"),
];

/// Sounds that learners mix up at the start of a syllable.
const STARTS: [(&str, &str); 14] = [
    ("zh", "z"),
    ("ch", "c"),
    ("sh", "s"),
    ("zh", "j"),
    ("ch", "q"),
    ("sh", "x"),
    ("b", "p"),
    ("d", "t"),
    ("g", "k"),
    ("n", "l"),
    ("r", "l"),
    ("f", "h"),
    ("z", "c"),
    ("j", "q"),
];

/// Sounds that learners mix up in the rest of a syllable.
const ENDS: [(&str, &str); 12] = [
    ("an", "ang"),
    ("en", "eng"),
    ("in", "ing"),
    ("uan", "uang"),
    ("ou", "uo"),
    ("ei", "ai"),
    ("ao", "ou"),
    ("ui", "ei"),
    ("ie", "ia"),
    ("e", "uo"),
    ("ü", "u"),
    ("iu", "iao"),
];

/// Whole syllables without a sound at the start, where the two lists above do not reach.
const WHOLE: [(&str, &str); 8] =
    [("yu", "yi"), ("yu", "wu"), ("yue", "ye"), ("you", "yao"), ("wo", "e"), ("er", "e"), ("yuan", "yan"), ("ya", "ye")];

/// Syllables without tone that sound like this one.
pub fn alike(base: &str) -> Vec<String> {
    let Some(s) = Syl::new(base, 1) else { return vec![] };
    let first = s.initial();
    let rest = &s.base[first.len()..];
    let swap = |list: &[(&str, &str)], x: &str| -> Vec<String> {
        list.iter().filter_map(|(a, b)| if *a == x { Some(b.to_string()) } else { (*b == x).then(|| a.to_string()) }).collect()
    };
    let mut out: Vec<String> = swap(&STARTS, first).into_iter().map(|f| format!("{f}{rest}")).collect();
    out.extend(swap(&ENDS, rest).into_iter().map(|r| format!("{first}{r}")));
    out.extend(swap(&WHOLE, &s.base));
    if first.is_empty() && s.base.ends_with("ng") {
        out.push(s.base[..s.base.len() - 1].to_string());
    } else if first.is_empty() && s.base.ends_with('n') {
        out.push(format!("{}g", s.base));
    }
    // Only spellings that stand for a syllable of their own.
    out.retain(|b| Syl::new(b, 1).is_some_and(|n| n.base == *b && n.base != s.base));
    out.sort();
    out.dedup();
    out
}

/// True when this reading may stand among the wrong options.
fn fair(w: &Word, r: &[Syl]) -> bool {
    let spoken = sandhi::apply(&[(w.w.clone(), w.syl.clone())]);
    let as_spoken = r.iter().zip(&w.syl).zip(&spoken).all(|((r, s), t)| r.base == s.base && r.tone == t.spoken);
    let zy = r.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" ");
    r != w.syl && !as_spoken && !ALSO_HEARD.contains(&(w.w.as_str(), zy.as_str()))
}

fn with(r: &[Syl], i: usize, s: Syl) -> Reading {
    let mut r = r.to_vec();
    r[i] = s;
    r
}

/// Three wrong readings. Where it is possible, the four options are the four tones of one
/// syllable, or two choices at two places, so that the right one does not stand out as the
/// one that resembles all the others.
pub fn wrong(rng: &mut Rng, w: &Word) -> Vec<Reading> {
    let toned: Vec<usize> = (0..w.syl.len()).filter(|i| w.syl[*i].tone != 5).collect();
    let tones = |i: usize| (1..=4).filter(move |t| *t != w.syl[i].tone).map(move |t| Syl { tone: t, ..w.syl[i].clone() });
    let bases = |i: usize| alike(&w.syl[i].base).into_iter().filter_map(move |b| Syl::new(&b, w.syl[i].tone));
    let mut four: Vec<Vec<Reading>> = toned.iter().map(|i| tones(*i).map(|s| with(&w.syl, *i, s)).collect()).collect();
    let mut pairs: Vec<Vec<Reading>> = Vec::new();
    for &i in &toned {
        for t in tones(i) {
            for j in 0..w.syl.len() {
                for b in bases(j) {
                    // The same syllable can change in its sound and in its tone.
                    let both = if i == j { Syl { tone: t.tone, ..b.clone() } } else { b.clone() };
                    let a = with(&w.syl, i, t.clone());
                    pairs.push(vec![a.clone(), with(&w.syl, j, b), with(&a, j, both)]);
                }
                for u in if j > i && w.syl[j].tone != 5 { tones(j).collect() } else { vec![] } {
                    let a = with(&w.syl, i, t.clone());
                    pairs.push(vec![a.clone(), with(&w.syl, j, u.clone()), with(&a, j, u)]);
                }
            }
        }
    }
    let ok = |set: &Vec<Reading>| set.iter().all(|r| fair(w, r));
    four.retain(ok);
    pairs.retain(ok);
    let from = if pairs.is_empty() || (!four.is_empty() && rng.below(5) < 2) { &four } else { &pairs };
    if !from.is_empty() {
        return from[rng.below(from.len())].clone();
    }
    // A word with neutral tones only, or one whose spoken tones rule the sets out.
    let mut any: Vec<Reading> = Vec::new();
    for i in 0..w.syl.len() {
        any.extend(bases(i).chain(tones(i)).map(|s| with(&w.syl, i, s)));
    }
    any.retain(|r| fair(w, r));
    rng.shuffle(&mut any);
    any.truncate(3);
    any
}
