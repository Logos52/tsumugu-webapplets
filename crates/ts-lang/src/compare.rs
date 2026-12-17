//! Comparing what a learner typed with what was wanted.

use crate::near_words::NEAR_WORDS;
use crate::syllable::Syl;

/// One step of the comparison of two readings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SylDiff {
    Same(Syl),
    /// The right syllable with another tone.
    Tone {
        want: Syl,
        got: Syl,
    },
    /// Another syllable, whatever its tone.
    Syllable {
        want: Syl,
        got: Syl,
    },
    Missing(Syl),
    Extra(Syl),
}

/// The result of a whole answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Correct,
    /// Every syllable is right and at least one tone is wrong.
    ToneOnly,
    /// A syllable is wrong, missing or extra.
    SyllableWrong,
}

/// One step of the comparison of two lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit<T> {
    Same(T),
    Wrong { want: T, got: T },
    Missing(T),
    Extra(T),
}

/// Aligns two lists at the lowest total cost. `sub` gives the cost of putting two items side
/// by side and `gap` the cost of leaving one out. The result holds pairs of indexes.
fn align<T>(want: &[T], got: &[T], gap: usize, sub: impl Fn(&T, &T) -> usize) -> Vec<(Option<usize>, Option<usize>)> {
    let (n, m) = (want.len(), got.len());
    // cost[i][j] is the cost of aligning want[i..] with got[j..].
    let mut cost = vec![vec![0; m + 1]; n + 1];
    for i in (0..=n).rev() {
        for j in (0..=m).rev() {
            cost[i][j] = match (i == n, j == m) {
                (true, _) => (m - j) * gap,
                (_, true) => (n - i) * gap,
                _ => (cost[i + 1][j + 1] + sub(&want[i], &got[j])).min(cost[i + 1][j] + gap).min(cost[i][j + 1] + gap),
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::with_capacity(n.max(m));
    while i < n || j < m {
        if i < n && j < m && cost[i][j] == cost[i + 1][j + 1] + sub(&want[i], &got[j]) {
            out.push((Some(i), Some(j)));
            i += 1;
            j += 1;
        } else if i < n && cost[i][j] == cost[i + 1][j] + gap {
            out.push((Some(i), None));
            i += 1;
        } else {
            out.push((None, Some(j)));
            j += 1;
        }
    }
    out
}

/// Compares two readings syllable by syllable, in the best alignment. A wrong tone costs less
/// than a wrong syllable, and a syllable that shares its initial or final with the wanted one
/// costs less than an unrelated one. The suffix ㄦ counts as the same in either spelling.
pub fn compare(want: &[Syl], got: &[Syl]) -> Vec<SylDiff> {
    let cost = |w: &Syl, g: &Syl| {
        if w.same_sound(g) {
            0
        } else if w.base == g.base {
            1
        } else if w.final_() == g.final_() || (w.initial() == g.initial() && w.initial() != "") {
            4
        } else {
            5
        }
    };
    align(want, got, 3, cost)
        .into_iter()
        .filter_map(|pair| {
            Some(match (pair.0.map(|i| &want[i]), pair.1.map(|j| &got[j])) {
                (Some(w), Some(g)) if w.same_sound(g) => SylDiff::Same(w.clone()),
                (Some(w), Some(g)) if w.base == g.base => SylDiff::Tone { want: w.clone(), got: g.clone() },
                (Some(w), Some(g)) => SylDiff::Syllable { want: w.clone(), got: g.clone() },
                (Some(w), None) => SylDiff::Missing(w.clone()),
                (None, Some(g)) => SylDiff::Extra(g.clone()),
                (None, None) => return None,
            })
        })
        .collect()
}

/// Sums up a comparison.
pub fn verdict(d: &[SylDiff]) -> Verdict {
    if d.iter().all(|x| matches!(x, SylDiff::Same(_))) {
        Verdict::Correct
    } else if d.iter().all(|x| matches!(x, SylDiff::Same(_) | SylDiff::Tone { .. })) {
        Verdict::ToneOnly
    } else {
        Verdict::SyllableWrong
    }
}

fn diff<T: Clone + PartialEq>(want: &[T], got: &[T]) -> Vec<Edit<T>> {
    // Two gaps cost more than one wrong item and less than two, so a word that moved is
    // shown as extra in one place and missing in the other, with the rest unchanged.
    align(want, got, 2, |w, g| if w == g { 0 } else { 3 })
        .into_iter()
        .filter_map(|(i, j)| {
            Some(match (i.map(|i| &want[i]), j.map(|j| &got[j])) {
                (Some(w), Some(g)) if w == g => Edit::Same(w.clone()),
                (Some(w), Some(g)) => Edit::Wrong { want: w.clone(), got: g.clone() },
                (Some(w), None) => Edit::Missing(w.clone()),
                (None, Some(g)) => Edit::Extra(g.clone()),
                (None, None) => return None,
            })
        })
        .collect()
}

/// Compares two texts character by character. Remove punctuation first when it should not
/// count.
pub fn diff_chars(want: &str, got: &str) -> Vec<Edit<char>> {
    diff(&want.chars().collect::<Vec<_>>(), &got.chars().collect::<Vec<_>>())
}

/// Compares two lists of words.
pub fn diff_words(want: &[String], got: &[String]) -> Vec<Edit<String>> {
    diff(want, got)
}

// ---------------------------------------------------------------- English glosses

/// Checks a typed English meaning against a gloss such as "to buy; purchase (formal)".
///
/// The gloss may hold several meanings, split by ";", "," or "/"; one is enough. Several
/// meanings may be typed, and then each must be in the gloss. Capitals, punctuation, articles,
/// a leading "to", plurals, British or American spelling and text in brackets do not matter.
/// One typing error is forgiven in a word of five to seven letters and two in a longer word,
/// unless the first letter is wrong or the typed word is another English word.
pub fn gloss_match(typed: &str, gloss: &str) -> bool {
    let mut accepted = meanings(&outside_brackets(gloss));
    // "you (plural)" may be answered with the bracketed words typed out.
    accepted.extend(meanings(&brackets_opened(gloss)));
    let mut answers = meanings(&outside_brackets(typed));
    if answers.is_empty() {
        answers = meanings(&brackets_opened(typed));
    }
    !answers.is_empty() && answers.iter().all(|a| accepted.iter().any(|m| same_meaning(a, m)))
}

fn is_open(c: char) -> bool {
    matches!(c, '(' | '[' | '（' | '【')
}

fn is_close(c: char) -> bool {
    matches!(c, ')' | ']' | '）' | '】')
}

/// The text without its brackets and what is in them.
fn outside_brackets(s: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if is_open(c) {
            depth += 1;
            out.push(' ');
        } else if is_close(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            out.push(c);
        }
    }
    out
}

/// The text with the brackets removed and their content kept. A separator inside brackets
/// does not start a new meaning.
fn brackets_opened(s: &str) -> String {
    let mut depth = 0usize;
    s.chars()
        .map(|c| {
            if is_open(c) {
                depth += 1;
                ' '
            } else if is_close(c) {
                depth = depth.saturating_sub(1);
                ' '
            } else if depth > 0 && is_separator(c) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn is_separator(c: char) -> bool {
    matches!(c, ';' | ',' | '/' | '；' | '，' | '、' | '／')
}

/// Splits a gloss into meanings and each meaning into plain lower-case words.
fn meanings(s: &str) -> Vec<Vec<String>> {
    s.split(is_separator).map(words).filter(|w| !w.is_empty()).collect()
}

fn words(s: &str) -> Vec<String> {
    let plain: String = s
        .chars()
        .filter(|c| !matches!(c, '\'' | '’' | '‘' | '.'))
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let all: Vec<&str> = plain.split_whitespace().collect();
    let mut kept = all.clone();
    if kept.len() > 1 && kept[0] == "to" {
        kept.remove(0);
    }
    kept.retain(|w| !matches!(*w, "a" | "an" | "the"));
    // A gloss may be nothing but an article, as for a word that means "the".
    let kept = if kept.is_empty() { all } else { kept };
    kept.into_iter().map(str::to_string).collect()
}

fn same_meaning(typed: &[String], want: &[String]) -> bool {
    let words_match = typed.len() == want.len() && typed.iter().zip(want).all(|(t, w)| same_word(t, w));
    // "ice cream", "ice-cream" and "icecream" are one answer.
    words_match || (typed.len() != want.len() && typed.concat() == want.concat())
}

fn same_word(typed: &str, want: &str) -> bool {
    let (t, w) = (american(typed), american(want));
    t == w || is_plural_of(&t, &w) || is_plural_of(&w, &t) || is_typo_of(typed, want)
}

const IRREGULAR_PLURALS: [(&str, &str); 14] = [
    ("man", "men"),
    ("woman", "women"),
    ("child", "children"),
    ("person", "people"),
    ("foot", "feet"),
    ("tooth", "teeth"),
    ("mouse", "mice"),
    ("goose", "geese"),
    ("knife", "knives"),
    ("wife", "wives"),
    ("leaf", "leaves"),
    ("shelf", "shelves"),
    ("half", "halves"),
    ("loaf", "loaves"),
];

/// Words whose form with -s or -es means something else.
const NOT_PLURAL: [&str; 14] =
    ["new", "good", "mean", "custom", "glass", "her", "our", "your", "their", "cloth", "art", "manner", "beside", "sometime"];

/// British spellings and the American ones. Both are in the list of known words, so neither
/// would pass as a typing error for the other. An entry of five letters or more also counts
/// inside a longer word (kilometre, neighbours).
const SPELLINGS: [(&str, &str); 37] = [
    ("colour", "color"),
    ("favour", "favor"),
    ("flavour", "flavor"),
    ("neighbour", "neighbor"),
    ("humour", "humor"),
    ("honour", "honor"),
    ("labour", "labor"),
    ("behaviour", "behavior"),
    ("harbour", "harbor"),
    ("rumour", "rumor"),
    ("centre", "center"),
    ("theatre", "theater"),
    ("metre", "meter"),
    ("litre", "liter"),
    ("fibre", "fiber"),
    ("grey", "gray"),
    ("mum", "mom"),
    ("travell", "travel"),
    ("cancell", "cancel"),
    ("programme", "program"),
    ("cheque", "check"),
    ("jewellery", "jewelry"),
    ("pyjamas", "pajamas"),
    ("aeroplane", "airplane"),
    ("storey", "story"),
    ("tyre", "tire"),
    ("plough", "plow"),
    ("organis", "organiz"),
    ("realis", "realiz"),
    ("recognis", "recogniz"),
    ("apologis", "apologiz"),
    ("practis", "practic"),
    ("doughnut", "donut"),
    ("yoghurt", "yogurt"),
    ("licence", "license"),
    ("defence", "defense"),
    ("moustache", "mustache"),
];

/// The American spelling of a word that has two.
fn american(word: &str) -> String {
    SPELLINGS
        .iter()
        .find_map(|(british, american)| {
            let inside = british.len() >= 5 && word.contains(british);
            (inside || word == *british).then(|| word.replace(british, american))
        })
        .unwrap_or_else(|| word.to_string())
}

/// True for pairs such as good and goods, which look like a plural and are two words.
fn false_plural(long: &str, word: &str) -> bool {
    NOT_PLURAL.contains(&word) && matches!(long.strip_prefix(word), Some("s" | "es"))
}

fn is_plural_of(plural: &str, word: &str) -> bool {
    if IRREGULAR_PLURALS.contains(&(word, plural)) {
        return true;
    }
    if word.len() < 3 || false_plural(plural, word) {
        return false;
    }
    let Some(stem) = plural.strip_suffix('s') else {
        return false;
    };
    let hissing = word.ends_with(['s', 'x', 'z']) || word.ends_with("ch") || word.ends_with("sh");
    if hissing {
        return stem.strip_suffix('e') == Some(word);
    }
    let y = word.strip_suffix('y').filter(|w| !w.ends_with(['a', 'e', 'o', 'u']));
    match y {
        Some(w) => stem.strip_suffix("ie") == Some(w),
        None => stem == word || (word.ends_with('o') && stem.strip_suffix('e') == Some(word)),
    }
}

fn is_typo_of(typed: &str, want: &str) -> bool {
    let (t, w): (Vec<char>, Vec<char>) = (typed.chars().collect(), want.chars().collect());
    let allowed = match w.len() {
        0..=4 => return false,
        5..=7 => 1,
        _ => 2,
    };
    // A wrong first letter is rare as a typing error and common between different words
    // (light, night, right).
    t.first() == w.first()
        && t.iter().all(|c| c.is_alphabetic())
        && t.len().abs_diff(w.len()) <= allowed
        && distance(&t, &w) <= allowed
        && !adds_ending(typed, want)
        && !adds_ending(want, typed)
        && !false_plural(typed, want)
        && !false_plural(want, typed)
        && !is_known(typed)
}

/// True when the word, or the word without a final -s, is in the list of English words.
fn is_known(word: &str) -> bool {
    let singular = word.strip_suffix('s').unwrap_or(word);
    NEAR_WORDS.split(' ').any(|known| known == word || known == singular)
}

/// True when `long` is `word` with an ending that makes another word of it, such as baked,
/// baker, taken or cloudy. A doubled last letter is a typing error instead.
fn adds_ending(long: &str, word: &str) -> bool {
    let ending = long.strip_prefix(word).unwrap_or_default();
    let doubled = ending.len() == 1 && word.ends_with(ending);
    ["d", "r", "n", "y", "ed", "er", "ly", "st"].contains(&ending) && !doubled
}

/// Number of letters to insert, delete, replace or swap with a neighbour.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            d[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let replace = d[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
                let mut least = replace.min(d[i - 1][j] + 1).min(d[i][j - 1] + 1);
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    least = least.min(d[i - 2][j - 2] + 1);
                }
                least
            };
        }
    }
    d[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syllable::{parse_pinyin, parse_zhuyin};

    fn s(p: &str) -> Vec<Syl> {
        parse_pinyin(p).unwrap()
    }
    fn one(p: &str) -> Syl {
        s(p).remove(0)
    }

    #[test]
    fn right_answer_in_the_other_script() {
        let d = compare(&s("zhuōzi"), &parse_zhuyin("ㄓㄨㄛ ˙ㄗ").unwrap());
        assert_eq!(d, [SylDiff::Same(one("zhuō")), SylDiff::Same(one("zi"))]);
        assert_eq!(verdict(&d), Verdict::Correct);
        let d = compare(&s("zhèr"), &parse_zhuyin("ㄓㄜˋ ˙ㄦ").unwrap());
        assert_eq!(verdict(&d), Verdict::Correct);
    }

    #[test]
    fn wrong_tone_and_wrong_syllable() {
        // 買 and 賣 differ in tone only.
        let d = compare(&s("mǎi"), &s("mài"));
        assert_eq!(d, [SylDiff::Tone { want: one("mǎi"), got: one("mài") }]);
        assert_eq!(verdict(&d), Verdict::ToneOnly);
        let d = compare(&s("shēngqì"), &s("shēnqì"));
        assert_eq!(d, [SylDiff::Syllable { want: one("shēng"), got: one("shēn") }, SylDiff::Same(one("qì"))]);
        assert_eq!(verdict(&d), Verdict::SyllableWrong);
    }

    #[test]
    fn missing_and_extra_syllables_are_placed() {
        let d = compare(&s("wǒ hěn hǎo"), &s("wǒ hǎo"));
        assert_eq!(d, [SylDiff::Same(one("wǒ")), SylDiff::Missing(one("hěn")), SylDiff::Same(one("hǎo"))]);
        assert_eq!(verdict(&d), Verdict::SyllableWrong);
        let d = compare(&s("xuéxiào"), &s("xué xí xiào"));
        assert_eq!(d[1], SylDiff::Extra(one("xí")));
        // The tone difference is found beside the gap: 圖書館 typed without 書.
        let d = compare(&s("túshūguǎn"), &s("túguān"));
        assert_eq!(d[1], SylDiff::Missing(one("shū")));
        assert_eq!(d[2], SylDiff::Tone { want: one("guǎn"), got: one("guān") });
        assert_eq!(compare(&[], &[]), []);
        assert_eq!(verdict(&compare(&s("hǎo"), &[])), Verdict::SyllableWrong);
    }

    #[test]
    fn characters_and_words() {
        assert_eq!(diff_chars("我在家", "我再家"), [Edit::Same('我'), Edit::Wrong { want: '在', got: '再' }, Edit::Same('家')]);
        assert_eq!(diff_chars("他去了", "他去"), [Edit::Same('他'), Edit::Same('去'), Edit::Missing('了')]);
        let w = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let d = diff_words(&w(&["我", "明天", "去", "學校"]), &w(&["我", "去", "學校", "明天"]));
        assert_eq!(
            d,
            [
                Edit::Same("我".to_string()),
                Edit::Missing("明天".to_string()),
                Edit::Same("去".to_string()),
                Edit::Same("學校".to_string()),
                Edit::Extra("明天".to_string()),
            ]
        );
    }

    #[test]
    fn gloss_accepts() {
        let g = "to buy; purchase (formal)";
        for t in ["buy", "to buy", "Buy!", " purchase ", "purchase (formal)", "purchse", "buy, purchase"] {
            assert!(gloss_match(t, g), "{t}");
        }
        for (t, g) in [
            ("a table", "table; desk"),
            ("desks", "table; desk"),
            ("table/desk", "table; desk"),
            ("bus", "buses"),
            ("cities", "city"),
            ("child", "children"),
            ("the ice cream", "ice-cream"),
            ("icecream", "ice cream"),
            ("dont want", "don't want"),
            ("you", "you (plural)"),
            ("you plural", "you (plural)"),
            ("question particle", "(question particle)"),
            ("restaraunt", "restaurant"),
            ("tommorow", "tomorrow"),
            ("huose", "house"),
            ("teacherr", "teacher"),
            ("color", "colour"),
            ("neighbors", "neighbour"),
            ("kilometer", "kilometre"),
            ("gray", "grey"),
            ("traveler", "traveller"),
            ("go to school", "to go to school"),
            ("to", "to; toward"),
            ("the", "the"),
            ("7-eleven", "7-Eleven"),
        ] {
            assert!(gloss_match(t, g), "{t} for {g}");
        }
    }

    #[test]
    fn gloss_refuses() {
        for (t, g) in [
            ("bay", "to buy"),
            ("car", "cat"),
            ("cats and dogs", "cat"),
            ("", "cat"),
            ("to", "to buy"),
            ("formal", "to buy; purchase (formal, written)"),
            ("written", "to buy; purchase (formal, written)"),
            ("horse", "house"),
            ("hose", "house"),
            ("night", "light"),
            ("quite", "quiet"),
            ("dessert", "desert"),
            ("mouth", "month"),
            ("sweat", "sweet"),
            ("impossible", "possible"),
            ("uncomfortable", "comfortable"),
            ("interested", "interesting"),
            ("news", "new"),
            ("baker", "to bake"),
            ("cloud", "cloudy"),
            ("crash", "crush"),
            ("flour", "floor"),
            ("glasses", "glass"),
            ("buy, sell", "to buy"),
            ("teh", "tea"),
            ("chicken", "kitchen"),
            // Everyday words that differ in one or two letters.
            ("tuesday", "thursday"),
            ("auction", "action"),
            ("basic", "basin"),
            ("choir", "chair"),
            ("charter", "character"),
            ("insert", "insect"),
            ("billing", "building"),
            ("director", "direction"),
            ("airline", "airplane"),
            ("composer", "computer"),
            ("interface", "interfere"),
            ("brooks", "books"),
            ("later", "layer"),
            ("massage", "message"),
            ("desert", "dessert"),
            ("good", "goods"),
            ("goods", "good"),
            ("custom", "customs"),
            ("besides", "beside"),
        ] {
            assert!(!gloss_match(t, g), "{t} for {g}");
        }
    }
}
