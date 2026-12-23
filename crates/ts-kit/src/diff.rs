use ts_core::prelude::*;
use ts_lang::compare::{Edit, SylDiff, diff_chars, diff_words};
use ts_lang::script::is_han;

type Pieces = Vec<(String, bool)>;

fn right<M>(shown: String) -> Node<M> {
    span().class("good").text(shown)
}

fn missing<M>(shown: String) -> Node<M> {
    span().class("add").text(shown).kid(note("missing"))
}

fn extra<M>(shown: String) -> Node<M> {
    span().class("gone").text(shown).kid(note("extra"))
}

fn note<M>(what: &str) -> Node<M> {
    span().class("sr").attr("lang", "en").text(format!(" ({what}) "))
}

fn corrected<M>(want: String, got: Pieces, what: &str) -> Node<M> {
    let written: String = got.iter().map(|p| p.0.as_str()).collect();
    let yours = got.into_iter().map(|(t, bad)| span().class_if(bad, "bad").text(t));
    span()
        .class("fix")
        .kid(span().class("add").text(want))
        .kid(span().class("yours").hidden_from_readers().kids(yours))
        .kid(note(&format!("you wrote {written}, {what}")))
}

pub fn syllables<M>(d: &[SylDiff], zhuyin: bool) -> Node<M> {
    let show = |s: &Syl| if zhuyin { s.zhuyin() } else { s.pinyin() };
    span().class("diff syl").class_if(zhuyin, "zh").attr_if(zhuyin, "lang", "zh-Hant-TW").kids(d.iter().map(|x| match x {
        SylDiff::Same(s) => right(show(s)),
        SylDiff::Tone { want, got } => corrected(show(want), pieces(want, got, zhuyin), "wrong tone"),
        SylDiff::Syllable { want, got } => corrected(show(want), pieces(want, got, zhuyin), "wrong"),
        SylDiff::Missing(s) => missing(show(s)),
        SylDiff::Extra(s) => extra(show(s)),
    }))
}

fn pieces(want: &Syl, got: &Syl, zhuyin: bool) -> Pieces {
    let (first, rest, tone) = (want.initial() != got.initial(), want.final_() != got.final_(), want.tone != got.tone);
    let cut = got.initial().len();
    let mut out: Pieces = if zhuyin {
        let (letters, mark) = got.zhuyin_parts();
        let head: String = letters.chars().take(usize::from(cut > 0)).collect();
        let tail = letters[head.len()..].to_string();
        let first = first || (rest && tail.is_empty());
        let mark = mark.map(String::from);
        let (before, after) = if mark.as_deref() == Some("˙") { (mark, None) } else { (None, mark.or(tone.then(|| "ˉ".into()))) };
        vec![(before.unwrap_or_default(), tone), (head, first), (tail, rest), (after.unwrap_or_default(), tone)]
    } else {
        let level = Syl::new(&got.base, 1).map(|s| s.pinyin()).unwrap_or_default();
        let vowel = got.base.chars().zip(level.chars()).position(|(a, b)| a != b).unwrap_or(cut);
        let all: Vec<char> = got.pinyin().chars().collect();
        let part = |from: usize, to: usize| all[from.min(all.len())..to.min(all.len())].iter().collect::<String>();
        vec![(part(0, cut), first), (part(cut, vowel), rest), (part(vowel, vowel + 1), rest || tone), (part(vowel + 1, all.len()), rest)]
    };
    out.retain(|(t, _)| !t.is_empty());
    out
}

pub fn chars<M>(want: &str, got: &str) -> Node<M> {
    edits(diff_chars(&ts_packs::strip(want), &ts_packs::strip(got)).into_iter().map(|e| match e {
        Edit::Same(c) => Edit::Same(c.to_string()),
        Edit::Wrong { want, got } => Edit::Wrong { want: want.to_string(), got: got.to_string() },
        Edit::Missing(c) => Edit::Missing(c.to_string()),
        Edit::Extra(c) => Edit::Extra(c.to_string()),
    }))
}

pub fn words<M>(want: &[String], got: &[String]) -> Node<M> {
    edits(diff_words(want, got).into_iter())
}

fn edits<M>(d: impl Iterator<Item = Edit<String>>) -> Node<M> {
    let d: Vec<Edit<String>> = d.collect();
    let chinese = d.iter().any(|e| match e {
        Edit::Same(s) | Edit::Missing(s) | Edit::Extra(s) => s.chars().any(is_han),
        Edit::Wrong { want, got } => want.chars().chain(got.chars()).any(is_han),
    });
    let line = if chinese { span().zh() } else { span() };
    line.class("diff").kids(d.into_iter().map(|e| match e {
        Edit::Same(c) => right(c),
        Edit::Wrong { want, got } => corrected(want, vec![(got, true)], "wrong"),
        Edit::Missing(c) => missing(c),
        Edit::Extra(c) => extra(c),
    }))
}

pub fn accepted(typed: &str, accept: &[String]) -> bool {
    let t = ts_packs::strip(typed);
    !t.is_empty() && accept.iter().any(|a| ts_packs::strip(a) == t)
}

pub fn nearest<'a>(typed: &str, accept: &'a [String]) -> &'a str {
    let t = ts_packs::strip(typed);
    let cost = |a: &str| diff_chars(&ts_packs::strip(a), &t).iter().filter(|e| !matches!(e, Edit::Same(_))).count();
    accept.iter().min_by_key(|a| cost(a)).map_or("", String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ts_lang::compare::compare;
    use ts_lang::syllable::parse_pinyin;

    #[test]
    fn answers_are_compared_without_punctuation() {
        let ok = vec!["我明天去".to_string(), "明天我去".to_string()];
        assert!(accepted("明天，我去。", &ok));
        assert!(!accepted("我去明天", &ok));
        assert!(!accepted(" ", &ok));
        assert_eq!(nearest("明天我走", &ok), "明天我去");
    }

    #[test]
    fn only_the_wrong_part_of_a_syllable_is_marked() {
        let marked = |want: &str, got: &str, zhuyin: bool| {
            let (want, got) = (parse_pinyin(want).unwrap(), parse_pinyin(got).unwrap());
            let show = |(t, bad): (String, bool)| if bad { format!("[{t}]") } else { t };
            pieces(&want[0], &got[0], zhuyin).into_iter().map(show).collect::<String>()
        };
        assert_eq!(marked("hǎo", "hāo", false), "h[ā]o");
        assert_eq!(marked("shū", "sū", false), "[s]ū");
        assert_eq!(marked("fàn", "fàng", false), "f[à][ng]");
        assert_eq!(marked("hǎo", "hāo", true), "ㄏㄠ[ˉ]");
        assert_eq!(marked("ma", "mā", true), "ㄇㄚ[ˉ]");
        assert_eq!(marked("mā", "ma", true), "[˙]ㄇㄚ");
        assert_eq!(marked("zhī", "chī", true), "[ㄔ]");
    }

    #[test]
    fn the_line_without_the_mistakes_is_the_right_answer() {
        fn line(n: &Node<()>, out: &mut String) {
            match n {
                Node::Text(t) => out.push_str(t),
                Node::El(e) if !["yours", "gone", "sr"].iter().any(|c| e.class.split(' ').any(|x| x == *c)) => {
                    e.kids.iter().for_each(|k| line(k, out));
                }
                _ => {}
            }
        }
        let read = |s: &str| parse_pinyin(s).unwrap();
        for got in ["wǒ xǐ huān nǐ", "wó xǐ", "wǒ wǒ sǐ huan ní", "xǐ huan nǐ"] {
            let mut out = String::new();
            line(&syllables(&compare(&read("wǒ xǐ huan nǐ"), &read(got)), false), &mut out);
            assert_eq!(out, "wǒxǐhuannǐ", "{got}");
        }
        let mut out = String::new();
        line(&chars("我喜歡你", "我洗歡迎你"), &mut out);
        assert_eq!(out, "我喜歡你");
    }
}
