//! Shows which part of a typed answer was wrong.

use ts_core::prelude::*;
use ts_lang::compare::{Edit, SylDiff, diff_chars, diff_words};

fn piece<M>(class: &str, said: &str, shown: String) -> Node<M> {
    let name = if said.is_empty() { empty() } else { span().class("sr").text(format!(" {said} ")) };
    span().class(class).kid(text(shown)).kid(name)
}

/// The learner's syllables, wrong parts marked. With a wrong tone only the tone is named.
pub fn syllables<M>(d: &[SylDiff], zhuyin: bool) -> Node<M> {
    let show = |s: &Syl| if zhuyin { s.zhuyin() } else { s.pinyin() };
    span().class("diff").class_if(zhuyin, "zh").attr_if(zhuyin, "lang", "zh-Hant-TW").kids(d.iter().map(|x| match x {
        SylDiff::Same(s) => piece("good", "", show(s)),
        SylDiff::Tone { got, .. } => piece("bad", "(wrong tone)", show(got)),
        SylDiff::Syllable { got, .. } => piece("bad", "(wrong)", show(got)),
        SylDiff::Missing(s) => piece("add", "(missing)", show(s)),
        SylDiff::Extra(s) => piece("gone", "(extra)", show(s)),
    }))
}

/// Typed characters against the right ones.
pub fn chars<M>(want: &str, got: &str) -> Node<M> {
    edits(diff_chars(&ts_packs::strip(want), &ts_packs::strip(got)).into_iter().map(|e| match e {
        Edit::Same(c) => Edit::Same(c.to_string()),
        Edit::Wrong { want, got } => Edit::Wrong { want: want.to_string(), got: got.to_string() },
        Edit::Missing(c) => Edit::Missing(c.to_string()),
        Edit::Extra(c) => Edit::Extra(c.to_string()),
    }))
}

/// Typed words against the right ones, word by word.
pub fn words<M>(want: &[String], got: &[String]) -> Node<M> {
    edits(diff_words(want, got).into_iter())
}

fn edits<M>(d: impl Iterator<Item = Edit<String>>) -> Node<M> {
    span().class("diff").zh().kids(d.map(|e| match e {
        Edit::Same(c) => piece("good", "", c),
        Edit::Wrong { got, .. } => piece("bad", "(wrong)", got),
        Edit::Missing(c) => piece("add", "(missing)", c),
        Edit::Extra(c) => piece("gone", "(extra)", c),
    }))
}

/// True when the typed sentence is one of the accepted ones, punctuation and spaces aside.
pub fn accepted(typed: &str, accept: &[String]) -> bool {
    let t = ts_packs::strip(typed);
    !t.is_empty() && accept.iter().any(|a| ts_packs::strip(a) == t)
}

/// The accepted answer that is nearest to what was typed, to compare against.
pub fn nearest<'a>(typed: &str, accept: &'a [String]) -> &'a str {
    let t = ts_packs::strip(typed);
    let cost = |a: &str| diff_chars(&ts_packs::strip(a), &t).iter().filter(|e| !matches!(e, Edit::Same(_))).count();
    accept.iter().min_by_key(|a| cost(a)).map_or("", String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_compared_without_punctuation() {
        let ok = vec!["我明天去".to_string(), "明天我去".to_string()];
        assert!(accepted("明天，我去。", &ok));
        assert!(!accepted("我去明天", &ok));
        assert!(!accepted(" ", &ok));
        assert_eq!(nearest("明天我走", &ok), "明天我去");
    }
}
