//! Checking a typed answer, and finding the parts of it that were wrong.

use ts_kit::lang::compare::{Edit, SylDiff, Verdict, compare, diff_words, gloss_match, verdict};
use ts_kit::lang::syllable::{Script, parse_pinyin_like, parse_zhuyin};
use ts_kit::prelude::*;

/// What the learner types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    #[default]
    Sound,
    Meaning,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Not pinyin and not zhuyin. The learner can correct it, and nothing is scored.
    Unreadable,
    /// Pinyin without any tone. The learner can add the tones, and nothing is scored.
    NoTones,
    Right,
    /// Right, with the tones as they change in speech, such as ní hǎo for 你好.
    AsSpoken,
    Wrong(ErrorType),
}

/// Reads a typed reading. `want` only decides where joined pinyin is split.
pub fn read(text: &str, want: &[Syl]) -> Option<(Script, Vec<Syl>)> {
    let zhuyin = || parse_zhuyin(text).map(|s| (Script::Zhuyin, s));
    parse_pinyin_like(text, want).map(|s| (Script::Pinyin, s)).or_else(zhuyin)
}

pub fn judge(ask: Ask, w: &Word, text: &str) -> Outcome {
    if ask == Ask::Meaning {
        return if gloss_match(text, &w.en) { Outcome::Right } else { Outcome::Wrong(ErrorType::Meaning) };
    }
    let Some((script, got)) = read(text, &w.syl) else { return Outcome::Unreadable };
    let toneless = |s: &[Syl]| s.iter().all(|s| s.tone == 5);
    if script == Script::Pinyin && toneless(&got) && !toneless(&w.syl) && !text.contains(['0', '5']) {
        return Outcome::NoTones;
    }
    match verdict(&compare(&w.syl, &got)) {
        Verdict::Correct => Outcome::Right,
        Verdict::ToneOnly if got == spoken(w) => Outcome::AsSpoken,
        Verdict::ToneOnly => Outcome::Wrong(ErrorType::Tone),
        Verdict::SyllableWrong => Outcome::Wrong(ErrorType::Syllable),
    }
}

/// The reading with the tones that change in speech.
fn spoken(w: &Word) -> Vec<Syl> {
    let tones = ts_kit::lang::sandhi::apply(&[(w.w.clone(), w.syl.clone())]);
    w.syl.iter().zip(tones).filter_map(|(s, t)| Syl::new(&s.base, t.spoken)).collect()
}

/// A piece of the answer as it is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Good,
    Bad,
    Missing,
    Extra,
}

/// One syllable or word of the answer, in pieces, with a note for screen readers.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub pieces: Vec<(String, Part)>,
    pub note: &'static str,
}

/// The typed syllables, in the script that was typed. Of a wrong syllable only the sound at
/// the start, the rest, or the tone is marked, whichever was different.
pub fn sound_parts(want: &[Syl], script: Script, got: &[Syl]) -> Vec<Shown> {
    let whole = |s: &Syl, part: Part, note: &'static str| {
        let text = if script == Script::Zhuyin { s.zhuyin() } else { s.pinyin() };
        Shown { pieces: vec![(text, part)], note }
    };
    let one = |d: SylDiff| match d {
        SylDiff::Same(s) => whole(&s, Part::Good, ""),
        SylDiff::Missing(s) => whole(&s, Part::Missing, "(missing)"),
        SylDiff::Extra(s) => whole(&s, Part::Extra, "(extra)"),
        SylDiff::Tone { got, .. } => Shown { pieces: pieces(&got, script, false, false, true), note: "(wrong tone)" },
        SylDiff::Syllable { want, got } => {
            let (first, rest) = (want.initial() != got.initial(), want.final_() != got.final_());
            Shown { pieces: pieces(&got, script, first, rest, want.tone != got.tone), note: "(wrong)" }
        }
    };
    compare(want, got).into_iter().map(one).collect()
}

fn pieces(s: &Syl, script: Script, first: bool, rest: bool, tone: bool) -> Vec<(String, Part)> {
    let part = |bad: bool| if bad { Part::Bad } else { Part::Good };
    let cut = s.initial().len();
    let mut out: Vec<(String, Part)> = Vec::new();
    match script {
        Script::Zhuyin => {
            let (letters, mark) = s.zhuyin_parts();
            let head: String = letters.chars().take(usize::from(cut > 0)).collect();
            let tail = letters[head.len()..].to_string();
            // ㄓ and ㄙ stand for the whole syllable, so there is no second letter to mark.
            let first = first || (rest && tail.is_empty());
            let dot = mark == Some('˙');
            if dot {
                out.push(("˙".into(), part(tone)));
            }
            out.push((head, part(first)));
            out.push((tail, part(rest)));
            match mark {
                Some(m) if !dot => out.push((m.to_string(), part(tone))),
                // The first tone has no mark, so one is shown when it is the mistake.
                None if tone => out.push(("ˉ".into(), Part::Bad)),
                _ => {}
            }
        }
        Script::Pinyin => {
            let marked = s.pinyin();
            out.push((marked[..cut].to_string(), part(first)));
            // The tone mark sits on one vowel: the place where the first tone would change the spelling.
            let vowel = Syl::new(&s.base, 1).map(|t| t.pinyin()).unwrap_or_default();
            let at = s.base.chars().zip(vowel.chars()).position(|(a, b)| a != b).unwrap_or(cut);
            let tail: Vec<char> = marked.chars().collect();
            let get = |r: std::ops::Range<usize>| tail[r.start.min(tail.len())..r.end.min(tail.len())].iter().collect::<String>();
            out.push((get(cut..at), part(rest)));
            out.push((get(at..at + 1), part(rest || tone)));
            out.push((get(at + 1..tail.len()), part(rest)));
        }
    }
    out.retain(|(t, _)| !t.is_empty());
    out
}

fn plain(s: &str) -> Vec<String> {
    let s: String = s.chars().filter(|c| !matches!(c, '\'' | '’' | '.')).flat_map(char::to_lowercase).collect();
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// The meanings of a gloss, without what is in brackets.
pub fn meanings(gloss: &str) -> Vec<String> {
    let mut depth = 0;
    let open: String = gloss
        .chars()
        .filter(|c| {
            depth += i32::from(*c == '(');
            let out = depth == 0;
            depth -= i32::from(*c == ')');
            out
        })
        .collect();
    open.split([';', ',', '/']).map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).collect()
}

/// The typed meaning word by word, against the meaning of the gloss that is nearest to it.
pub fn meaning_parts(gloss: &str, text: &str) -> Vec<Shown> {
    let mut out = Vec::new();
    for typed in text.split([';', ',', '/']).filter(|t| !plain(t).is_empty()) {
        let all = |part: Part, note| plain(typed).into_iter().map(move |w| Shown { pieces: vec![(w, part)], note });
        if gloss_match(typed, gloss) {
            out.extend(all(Part::Good, ""));
            continue;
        }
        // A word with a small typing error counts as the word itself.
        let against = |m: &str| {
            let want = plain(m);
            let same = |g: &String| want.iter().find(|w| gloss_match(g, w)).unwrap_or(g).clone();
            diff_words(&want, &plain(typed).iter().map(same).collect::<Vec<_>>())
        };
        let hits = |d: &[Edit<String>]| d.iter().filter(|e| matches!(e, Edit::Same(w) if w != "to")).count();
        let best = meanings(gloss).iter().map(|m| against(m)).max_by_key(|d| (hits(d), std::cmp::Reverse(d.len())));
        match best {
            Some(d) if hits(&d) > 0 => out.extend(d.into_iter().map(|e| match e {
                Edit::Same(w) => Shown { pieces: vec![(w, Part::Good)], note: "" },
                Edit::Wrong { got, .. } => Shown { pieces: vec![(got, Part::Bad)], note: "(wrong)" },
                Edit::Missing(w) => Shown { pieces: vec![(w, Part::Missing)], note: "(missing)" },
                Edit::Extra(w) => Shown { pieces: vec![(w, Part::Extra)], note: "(extra)" },
            })),
            _ => out.extend(all(Part::Bad, "(wrong)")),
        }
    }
    out
}

/// The answer on the screen, with only the wrong pieces marked.
pub fn show<M>(parts: &[Shown], ask: Ask) -> Node<M> {
    let class = |p: Part| match p {
        Part::Good => "good",
        Part::Bad => "bad",
        Part::Missing => "add",
        Part::Extra => "gone",
    };
    span().class("typed").class(if ask == Ask::Sound { "sound" } else { "words" }).attr_if(ask == Ask::Sound, "lang", "zh-Hant-TW").kids(
        parts.iter().map(|s| {
            let han = s.pieces.iter().any(|(t, _)| t.chars().any(ts_kit::lang::script::is_han));
            span()
                .class("one")
                .attr_if(han, "lang", "zh-Hant-TW")
                .kids(s.pieces.iter().map(|(t, p)| span().class(class(*p)).text(t.clone())))
                .kid(when(!s.note.is_empty(), || span().class("sr").attr("lang", "en").text(format!(" {} ", s.note))))
        }),
    )
}
