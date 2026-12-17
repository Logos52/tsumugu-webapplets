//! Mandarin syllables, written in pinyin or in zhuyin.

use crate::syllable_table::BASES;

/// One syllable with its tone.
///
/// `base` is toneless pinyin, with "ü" where the spelling needs it: "lü", "zhuo", "er".
/// The base "r" is the suffix ㄦ that merges with the syllable before it (這兒 zhèr).
/// It always has the neutral tone.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Syl {
    pub base: String,
    /// 1 to 4, or 5 for the neutral tone.
    pub tone: u8,
}

/// The writing system a reading was typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Script {
    Pinyin,
    Zhuyin,
}

/// Pinyin initials. The two-letter ones come first so that "zh" is found before "z".
const INITIALS: [&str; 21] = ["zh", "ch", "sh", "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q", "x", "r", "z", "c", "s"];

/// Vowels with the four tone marks.
const MARKS: [(char, [&str; 4]); 7] = [
    ('a', ["ā", "á", "ǎ", "à"]),
    ('e', ["ē", "é", "ě", "è"]),
    ('i', ["ī", "í", "ǐ", "ì"]),
    ('o', ["ō", "ó", "ǒ", "ò"]),
    ('u', ["ū", "ú", "ǔ", "ù"]),
    ('ü', ["ǖ", "ǘ", "ǚ", "ǜ"]),
    // Unicode has no single character for the first and third tone of ê.
    ('ê', ["ê\u{304}", "ế", "ê\u{30c}", "ề"]),
];

/// Every toneless syllable of Taiwan Mandarin with its zhuyin, in zhuyin order.
/// The suffix "r" is not in the list, because it is not a syllable by itself.
pub fn all_bases() -> &'static [(&'static str, &'static str)] {
    BASES
}

fn zhuyin_of(base: &str) -> Option<&'static str> {
    if base == "r" {
        return Some("ㄦ");
    }
    BASES.iter().find(|(p, _)| *p == base).map(|(_, z)| *z)
}

fn base_of_zhuyin(letters: &str) -> Option<&'static str> {
    BASES.iter().find(|(_, z)| *z == letters).map(|(p, _)| *p)
}

/// The table spelling of a base: "v" for ü, "lue" for "lüe" and "jü" for "ju" are accepted.
fn canonical_base(s: &str) -> Option<&'static str> {
    let find = |s: &str| BASES.iter().find(|(p, _)| *p == s).map(|(p, _)| *p);
    if let Some(b) = find(s) {
        return Some(b);
    }
    match s {
        "r" => return Some("r"),
        "lue" => return Some("lüe"),
        "nue" => return Some("nüe"),
        _ => {}
    }
    let umlaut = s.replace('v', "ü");
    if let Some(b) = find(&umlaut) {
        return Some(b);
    }
    // After j, q, x and y the dots are never written, but learners do type them.
    if umlaut.starts_with(['j', 'q', 'x', 'y']) {
        return find(&umlaut.replace('ü', "u"));
    }
    None
}

/// Index, counted in characters, of the vowel that carries the tone mark.
fn mark_index(base: &str) -> Option<usize> {
    let chars: Vec<char> = base.chars().collect();
    if let Some(i) = chars.iter().position(|c| matches!(c, 'a' | 'e' | 'ê')) {
        return Some(i);
    }
    if let Some(i) = base.find("ou") {
        return Some(base[..i].chars().count());
    }
    chars.iter().rposition(|c| matches!(c, 'i' | 'o' | 'u' | 'ü'))
}

impl Syl {
    /// Makes a syllable from toneless pinyin and a tone from 1 to 5. Returns `None` when
    /// the syllable does not exist in Mandarin or the tone is out of range.
    pub fn new(base: &str, tone: u8) -> Option<Syl> {
        let base = canonical_base(&base.to_lowercase())?;
        let tone_ok = if base == "r" { tone == 5 } else { (1..=5).contains(&tone) };
        tone_ok.then(|| Syl { base: base.to_string(), tone })
    }

    /// Pinyin with the tone mark on the right vowel: "zhuō", "lǜ", "zi".
    pub fn pinyin(&self) -> String {
        let Some(at) = mark_index(&self.base).filter(|_| (1..=4).contains(&self.tone)) else {
            return self.base.clone();
        };
        let mut out = String::with_capacity(self.base.len() + 2);
        for (i, c) in self.base.chars().enumerate() {
            match MARKS.iter().find(|(v, _)| i == at && *v == c) {
                Some((_, marked)) => out.push_str(marked[usize::from(self.tone) - 1]),
                None => out.push(c),
            }
        }
        out
    }

    /// Pinyin with the tone as a number: "zhuo1", "zi5".
    pub fn pinyin_number(&self) -> String {
        format!("{}{}", self.base, self.tone)
    }

    /// Zhuyin. The dot of a neutral syllable comes first, as in Taiwan dictionaries. The
    /// first tone has no mark. The suffix "r" is written ㄦ without a dot.
    pub fn zhuyin(&self) -> String {
        match self.zhuyin_parts() {
            (letters, None) => letters,
            (letters, Some('˙')) => format!("˙{letters}"),
            (letters, Some(mark)) => format!("{letters}{mark}"),
        }
    }

    /// Zhuyin letters and tone mark apart, for vertical layout. The mark is one of ˊ ˇ ˋ ˙,
    /// or `None` for the first tone and for the suffix "r".
    pub fn zhuyin_parts(&self) -> (String, Option<char>) {
        let letters = zhuyin_of(&self.base).unwrap_or_default().to_string();
        let mark = match self.tone {
            2 => Some('ˊ'),
            3 => Some('ˇ'),
            4 => Some('ˋ'),
            5 if self.base != "r" => Some('˙'),
            _ => None,
        };
        (letters, mark)
    }

    /// The pinyin initial: "zh", "b", or "" when there is none. The letters y and w are
    /// spellings of the vowel, so "yi" and "wu" have no initial.
    pub fn initial(&self) -> &'static str {
        if self.base == "r" {
            return "";
        }
        INITIALS.iter().find(|i| self.base.starts_with(**i)).copied().unwrap_or("")
    }

    /// The pinyin final in the form used after an initial, with ü always shown: "ju" gives
    /// "ü", "yan" gives "ian", "you" gives "iu", "wen" gives "un". The final of "zhi" and
    /// "si" is given as "i", as it is spelled.
    pub fn final_(&self) -> String {
        let initial = self.initial();
        let rest = &self.base[initial.len()..];
        if matches!(initial, "j" | "q" | "x") {
            return rest.strip_prefix('u').map_or_else(|| rest.to_string(), |r| format!("ü{r}"));
        }
        match self.base.as_str() {
            "yi" | "yin" | "ying" => self.base[1..].to_string(),
            "you" => "iu".to_string(),
            "yong" => "iong".to_string(),
            "wu" => "u".to_string(),
            "wei" => "ui".to_string(),
            "wen" => "un".to_string(),
            b if b.starts_with("yu") => format!("ü{}", &b[2..]),
            b if b.starts_with('y') => format!("i{}", &b[1..]),
            b if b.starts_with('w') => format!("u{}", &b[1..]),
            _ => rest.to_string(),
        }
    }

    /// True when two readings stand for the same sound. The suffix ㄦ is written as "r" or
    /// as a neutral "er", and a lone unmarked ㄦ reads as a first tone; these count as equal.
    pub fn same_sound(&self, other: &Syl) -> bool {
        let suffix = |s: &Syl| s.base == "r" || (s.base == "er" && matches!(s.tone, 1 | 5));
        self == other || ((self.base == "r" || other.base == "r") && suffix(self) && suffix(other))
    }
}

// ---------------------------------------------------------------- pinyin

/// One piece of typed pinyin.
#[derive(Clone, Copy, PartialEq)]
enum Piece {
    /// A letter and the tone mark on it.
    Letter(char, Option<u8>),
    Digit(u8),
    /// A space, hyphen or apostrophe. No syllable runs across it.
    Break,
}

/// Splits a letter with diacritics into the plain letter and its tone.
fn split_letter(c: char) -> (char, Option<u8>) {
    for (vowel, marked) in MARKS {
        for (tone, m) in (1..).zip(marked) {
            if m.chars().eq([c]) {
                return (vowel, Some(tone));
            }
        }
    }
    // The breve is often typed in place of the third-tone mark.
    match c {
        'ă' => ('a', Some(3)),
        'ĕ' => ('e', Some(3)),
        'ĭ' => ('i', Some(3)),
        'ŏ' => ('o', Some(3)),
        'ŭ' => ('u', Some(3)),
        'v' => ('ü', None),
        _ => (c, None),
    }
}

fn pinyin_pieces(s: &str) -> Option<Vec<Piece>> {
    let mut out: Vec<Piece> = Vec::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        let piece = match c {
            '0' | '5' => Piece::Digit(5),
            '1'..='4' => Piece::Digit(c as u8 - b'0'),
            '\'' | '’' | '‘' | 'ʼ' | '`' | '-' | '‐' | '‑' | '–' | '·' => Piece::Break,
            c if c.is_whitespace() => Piece::Break,
            // Combining marks and the colon of "u:" change the letter before them.
            '\u{300}' | '\u{301}' | '\u{304}' | '\u{306}' | '\u{30c}' => {
                let Some(Piece::Letter(_, tone @ None)) = out.last_mut() else {
                    return None;
                };
                *tone = Some(match c {
                    '\u{304}' => 1,
                    '\u{301}' => 2,
                    '\u{300}' => 4,
                    _ => 3,
                });
                continue;
            }
            '\u{308}' | ':' => {
                let Some(Piece::Letter(l @ 'u', _)) = out.last_mut() else {
                    return None;
                };
                *l = 'ü';
                continue;
            }
            '\u{302}' => {
                let Some(Piece::Letter(l @ 'e', _)) = out.last_mut() else {
                    return None;
                };
                *l = 'ê';
                continue;
            }
            c => {
                let (letter, tone) = split_letter(c);
                if !letter.is_ascii_lowercase() && !matches!(letter, 'ü' | 'ê') {
                    return None;
                }
                Piece::Letter(letter, tone)
            }
        };
        out.push(piece);
    }
    Some(out)
}

/// What makes one split worse than another, most serious first: a syllable that starts with
/// a vowel and has no apostrophe before it, a tone mark on the wrong vowel, and the number
/// of syllables.
type Cost = (usize, usize, usize);

/// A syllable, or two with the suffix "r", that starts at some position.
struct Candidate {
    syls: Vec<Syl>,
    end: usize,
    cost: Cost,
}

/// Every syllable that can start at `at`, longest first.
fn pinyin_candidates(p: &[Piece], at: usize) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut letters = String::new();
    let mut marks: Vec<(usize, u8)> = Vec::new();
    // "zhuang" is the longest syllable.
    for (n, piece) in p[at..].iter().take(6).enumerate() {
        let Piece::Letter(c, tone) = *piece else {
            break;
        };
        letters.push(c);
        marks.extend(tone.map(|t| (n, t)));
        if marks.len() > 1 {
            break;
        }
        let Some(base) = canonical_base(&letters) else {
            continue;
        };
        let end = at + n + 1;
        let joined = at > 0 && matches!(p[at - 1], Piece::Letter(..));
        let misplaced = marks.first().is_some_and(|(i, _)| base != "r" && Some(*i) != mark_index(base));
        let cost = (usize::from(joined && base.starts_with(['a', 'e', 'o', 'ê'])), usize::from(misplaced), 1);
        let mark = marks.first().map(|(_, t)| *t);
        let digit = match p.get(end) {
            Some(Piece::Digit(d)) => Some(*d),
            _ => None,
        };
        let (tone, end) = match (mark, digit) {
            (Some(_), Some(_)) => continue,
            (Some(t), None) => (t, end),
            (None, Some(d)) => (d, end + 1),
            (None, None) => (5, end),
        };
        if let Some(s) = Syl::new(base, tone) {
            out.push(Candidate { syls: vec![s], end, cost });
        }
        // In "zher4" the number belongs to the syllable before the suffix.
        if let (None, None, Some(Piece::Letter('r', None)), Some(Piece::Digit(d))) = (mark, digit, p.get(end), p.get(end + 1))
            && let (Some(s), Some(r)) = (Syl::new(base, *d), Syl::new("r", 5))
        {
            out.push(Candidate { syls: vec![s, r], end: end + 2, cost: (cost.0, cost.1, 2) });
        }
    }
    out.reverse();
    out
}

/// Reads pinyin. Returns `None` when the text is not pinyin from beginning to end.
///
/// Accepts tone marks in any Unicode normalisation, tone numbers (`ma3`; `ma5` and `ma0` for
/// the neutral tone), upper case, "v" or "u:" for ü, and "lue" and "nue" for "lüe" and "nüe".
/// A syllable without a tone is neutral. Syllables may be joined or separated by spaces,
/// hyphens or apostrophes.
///
/// Joined syllables are split by the spelling rule of pinyin: a syllable that begins with a,
/// e or o needs an apostrophe in front of it inside a word. So "xian" is one syllable and
/// "xi'an" two, "fangan" is fan + gan (反感) and "fang'an" is fang + an (方案). When only a
/// split that breaks the rule fits, as in "nüer", that split is used. [`parse_pinyin_like`]
/// is for checking a typed answer, where the other split should count as well.
pub fn parse_pinyin(s: &str) -> Option<Vec<Syl>> {
    let p = pinyin_pieces(s)?;
    // best[i] is the cheapest way to read everything from i on.
    let mut best: Vec<Option<(Cost, Vec<Syl>)>> = vec![None; p.len() + 1];
    best[p.len()] = Some(((0, 0, 0), Vec::new()));
    for at in (0..p.len()).rev() {
        if p[at] == Piece::Break {
            best[at] = best[at + 1].clone();
            continue;
        }
        for c in pinyin_candidates(&p, at) {
            let Some((rest, tail)) = &best[c.end] else {
                continue;
            };
            let total = (c.cost.0 + rest.0, c.cost.1 + rest.1, c.cost.2 + rest.2);
            if best[at].as_ref().is_none_or(|(b, _)| total < *b) {
                best[at] = Some((total, c.syls.iter().chain(tail).cloned().collect()));
            }
        }
    }
    best.swap_remove(0).map(|(_, syls)| syls).filter(|s| !s.is_empty())
}

/// Reads pinyin typed as an answer to `want`. When the letters can be split into exactly the
/// syllables of `want`, that split is returned, with the tones that were typed. Otherwise the
/// result is that of [`parse_pinyin`]. "fangan" is then accepted for 方案 and for 反感.
pub fn parse_pinyin_like(s: &str, want: &[Syl]) -> Option<Vec<Syl>> {
    fn follow(p: &[Piece], at: usize, want: &[Syl], out: &mut Vec<Syl>) -> bool {
        match (p.get(at), want.first()) {
            (None, None) => return true,
            (Some(Piece::Break), _) => return follow(p, at + 1, want, out),
            (None, _) | (_, None) => return false,
            _ => {}
        }
        for c in pinyin_candidates(p, at) {
            let fits = c.syls.len() <= want.len() && c.syls.iter().zip(want).all(|(got, want)| got.base == want.base);
            if fits {
                let len = out.len();
                out.extend(c.syls.iter().cloned());
                if follow(p, c.end, &want[c.syls.len()..], out) {
                    return true;
                }
                out.truncate(len);
            }
        }
        false
    }
    let p = pinyin_pieces(s)?;
    let mut out = Vec::new();
    if !want.is_empty() && follow(&p, 0, want, &mut out) {
        return Some(out);
    }
    parse_pinyin(s)
}

/// Writes syllables as one word, with an apostrophe where the spelling needs it: "zhuōzi",
/// "xī'ān", "zhèr".
pub fn join_pinyin(syls: &[Syl]) -> String {
    let mut out = String::new();
    for s in syls {
        if !out.is_empty() && s.base.starts_with(['a', 'e', 'o', 'ê']) {
            out.push('\'');
        }
        out.push_str(&s.pinyin());
    }
    out
}

// ---------------------------------------------------------------- zhuyin

fn is_zhuyin_letter(c: char) -> bool {
    ('ㄅ'..='ㄩ').contains(&c)
}

fn zhuyin_tone(c: char) -> Option<u8> {
    match c {
        'ˉ' => Some(1),
        'ˊ' => Some(2),
        'ˇ' => Some(3),
        'ˋ' => Some(4),
        '˙' => Some(5),
        _ => None,
    }
}

/// Every syllable that can start at `at`, longest first, with the position after it.
fn zhuyin_candidates(chars: &[char], at: usize) -> Vec<(Syl, usize)> {
    let dotted = chars[at] == '˙';
    let start = at + usize::from(dotted);
    let mut out = Vec::new();
    let mut letters = String::new();
    for (n, c) in chars[start..].iter().take(3).enumerate() {
        if !is_zhuyin_letter(*c) {
            break;
        }
        letters.push(*c);
        let Some(base) = base_of_zhuyin(&letters) else {
            continue;
        };
        let end = start + n + 1;
        let mark = chars.get(end).copied().and_then(zhuyin_tone);
        let mut add = |base: &str, tone: u8, end: usize| {
            out.extend(Syl::new(base, tone).map(|s| (s, end)));
        };
        if dotted {
            add(base, 5, end);
        } else if let Some(tone) = mark {
            add(base, tone, end + 1);
            // A dot between two syllables belongs to the one after it, as in ㄓㄨㄛ˙ㄗ.
            // The caller prefers the candidate that comes later in this list.
            if tone == 5 && chars.get(end + 1).copied().is_some_and(is_zhuyin_letter) {
                add(base, 1, end);
            }
        } else if base == "er" && chars[..at].iter().any(|c| is_zhuyin_letter(*c)) {
            add("r", 5, end);
        } else {
            add(base, 1, end);
        }
    }
    out.reverse();
    out
}

/// Reads zhuyin. Returns `None` when the text is not zhuyin from beginning to end.
///
/// The neutral-tone dot may stand before or after its syllable. The first tone has no mark or
/// ˉ. Spaces between syllables are optional. An unmarked ㄦ after another syllable is the
/// suffix "r". Characters that only look like zhuyin, such as 一 or 丨 for ㄧ, are refused.
pub fn parse_zhuyin(s: &str) -> Option<Vec<Syl>> {
    let chars: Vec<char> = s.chars().collect();
    let mut best: Vec<Option<Vec<Syl>>> = vec![None; chars.len() + 1];
    best[chars.len()] = Some(Vec::new());
    for at in (0..chars.len()).rev() {
        if chars[at].is_whitespace() {
            best[at] = best[at + 1].clone();
            continue;
        }
        for (syl, end) in zhuyin_candidates(&chars, at) {
            let Some(tail) = &best[end] else { continue };
            if best[at].as_ref().is_none_or(|b| tail.len() + 1 < b.len()) {
                best[at] = Some(std::iter::once(syl).chain(tail.iter().cloned()).collect());
            }
        }
    }
    best.swap_remove(0).filter(|s| !s.is_empty())
}

/// Reads a reading in either script and says which one it was.
pub fn parse_any(s: &str) -> Option<(Script, Vec<Syl>)> {
    if s.chars().any(is_zhuyin_letter) {
        parse_zhuyin(s).map(|v| (Script::Zhuyin, v))
    } else {
        parse_pinyin(s).map(|v| (Script::Pinyin, v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(v: Option<Vec<Syl>>) -> String {
        v.map_or("none".into(), |v| v.iter().map(Syl::pinyin_number).collect::<Vec<_>>().join(" "))
    }
    fn py(s: &str) -> String {
        numbers(parse_pinyin(s))
    }
    fn zy(s: &str) -> String {
        numbers(parse_zhuyin(s))
    }

    #[test]
    fn table_is_complete_and_unique() {
        let t = all_bases();
        assert!((405..=417).contains(&t.len()), "{}", t.len());
        for (i, (p, z)) in t.iter().enumerate() {
            assert!(!t[..i].iter().any(|(q, y)| q == p || y == z), "{p} {z} is listed twice");
            assert!(z.chars().all(is_zhuyin_letter), "{z}");
        }
        for (p, z) in [
            ("zhuo", "ㄓㄨㄛ"),
            ("lü", "ㄌㄩ"),
            ("nüe", "ㄋㄩㄝ"),
            ("er", "ㄦ"),
            ("shi", "ㄕ"),
            ("xiong", "ㄒㄩㄥ"),
            ("wen", "ㄨㄣ"),
            ("dun", "ㄉㄨㄣ"),
            ("weng", "ㄨㄥ"),
            ("dong", "ㄉㄨㄥ"),
            ("ju", "ㄐㄩ"),
            ("yue", "ㄩㄝ"),
            ("liu", "ㄌㄧㄡ"),
            ("gui", "ㄍㄨㄟ"),
            ("yai", "ㄧㄞ"),
        ] {
            assert!(t.contains(&(p, z)), "{p} {z}");
        }
    }

    #[test]
    fn every_syllable_survives_both_scripts_in_every_tone() {
        for (base, _) in all_bases() {
            for tone in 1..=5 {
                let s = Syl::new(base, tone).unwrap();
                let one = vec![s.clone()];
                assert_eq!(parse_pinyin(&s.pinyin()), Some(one.clone()), "{}", s.pinyin());
                assert_eq!(parse_pinyin(&s.pinyin_number()), Some(one.clone()));
                assert_eq!(parse_zhuyin(&s.zhuyin()), Some(one), "{}", s.zhuyin());
            }
        }
    }

    #[test]
    fn every_pair_of_syllables_survives_joining() {
        // Only these first letters can also end the syllable before, or follow it directly.
        let open = |b: &str| b.starts_with(['a', 'e', 'o', 'ê', 'n', 'g', 'r']);
        for (a, _) in all_bases() {
            for (b, _) in all_bases().iter().filter(|(b, _)| open(b)) {
                let pair = vec![Syl::new(a, 5).unwrap(), Syl::new(b, 5).unwrap()];
                let joined = join_pinyin(&pair);
                assert_eq!(parse_pinyin(&joined), Some(pair), "{joined}");
            }
        }
    }

    #[test]
    fn tone_mark_sits_on_the_right_vowel() {
        for (n, marked) in [
            ("hao3", "hǎo"),
            ("gui4", "guì"),
            ("jiu3", "jiǔ"),
            ("dou1", "dōu"),
            ("lü4", "lǜ"),
            ("xue2", "xué"),
            ("xiong2", "xióng"),
            ("huai4", "huài"),
            ("er4", "èr"),
            ("nüe4", "nüè"),
        ] {
            assert_eq!(parse_pinyin(n).unwrap()[0].pinyin(), marked);
        }
        assert_eq!(Syl::new("zi", 5).unwrap().pinyin(), "zi");
    }

    #[test]
    fn pinyin_forms() {
        assert_eq!(py("zhuōzi"), "zhuo1 zi5");
        assert_eq!(py("ma3"), "ma3");
        assert_eq!(py("ma0"), "ma5");
        assert_eq!(py("ni3hao3"), "ni3 hao3");
        assert_eq!(py("NǏ HǍO"), "ni3 hao3");
        assert_eq!(py("Tái-wān"), "tai2 wan1");
        assert_eq!(py("lv4"), "lü4");
        assert_eq!(py("lu:4se4"), "lü4 se4");
        assert_eq!(py("lu4"), "lu4");
        assert_eq!(py("lüèduó"), "lüe4 duo2");
        assert_eq!(py("lue4"), "lüe4");
        assert_eq!(py("nüèdài"), "nüe4 dai4");
        assert_eq!(py("qǜ"), "qu4");
        assert_eq!(py("shēntǐ jiànkāng"), "shen1 ti3 jian4 kang1");
    }

    #[test]
    fn pinyin_in_any_normalisation() {
        // "nǚ" composed, fully decomposed, and half decomposed in both orders.
        for s in ["nǚ", "nu\u{308}\u{30c}", "nü\u{30c}", "nu\u{30c}\u{308}", "nǔ\u{308}"] {
            assert_eq!(py(s), "nü3", "{s:?}");
        }
        assert_eq!(py("ha\u{30c}o"), "hao3");
        assert_eq!(py("hăo"), "hao3");
    }

    #[test]
    fn pinyin_splits() {
        assert_eq!(py("xian"), "xian5");
        assert_eq!(py("xi'an"), "xi5 an5");
        assert_eq!(py("xī’ān"), "xi1 an1");
        assert_eq!(py("xīān"), "xi1 an1");
        assert_eq!(py("fǎngǎn"), "fan3 gan3");
        assert_eq!(py("fāng'àn"), "fang1 an4");
        assert_eq!(py("nǚér"), "nü3 er2");
        assert_eq!(py("nǚ'ér"), "nü3 er2");
        assert_eq!(py("shí'èr"), "shi2 er4");
        assert_eq!(py("dòngwùyuán"), "dong4 wu4 yuan2");
    }

    #[test]
    fn a_wanted_answer_decides_an_open_split() {
        let want = parse_pinyin("fāng'àn").unwrap();
        assert_eq!(numbers(parse_pinyin_like("fangan", &want)), "fang5 an5");
        assert_eq!(numbers(parse_pinyin_like("fang1an4", &want)), "fang1 an4");
        // The apostrophe still counts when it is typed.
        assert_eq!(numbers(parse_pinyin_like("fan'gan", &want)), "fan5 gan5");
        assert_eq!(numbers(parse_pinyin_like("hao3", &want)), "hao3");
        assert_eq!(parse_pinyin_like("hello", &want), None);
    }

    #[test]
    fn er_suffix() {
        for s in ["zhèr", "zhè r", "zhe4r", "zher4", "zhe4r5"] {
            assert_eq!(py(s), "zhe4 r5", "{s}");
        }
        assert_eq!(py("èr"), "er4");
        assert_eq!(py("er2zi5"), "er2 zi5");
        assert_eq!(zy("ㄓㄜˋㄦ"), "zhe4 r5");
        assert_eq!(zy("ㄓㄜˋ ㄦ"), "zhe4 r5");
        assert_eq!(zy("ㄦˊ ˙ㄗ"), "er2 zi5");
        assert_eq!(join_pinyin(&parse_zhuyin("ㄓㄜˋ ㄦ").unwrap()), "zhèr");
        let (r, er) = (Syl::new("r", 5).unwrap(), Syl::new("er", 5).unwrap());
        assert!(r.same_sound(&er) && er.same_sound(&r));
        assert!(!r.same_sound(&Syl::new("er", 2).unwrap()));
        assert!(!er.same_sound(&Syl::new("er", 1).unwrap()));
        assert_eq!(Syl::new("r", 2), None);
    }

    #[test]
    fn not_pinyin() {
        for s in ["", "  ", "'", "hello", "ma6", "3", "mǎ3", "zh", "你好", "má́", "bva", "ma 3"] {
            assert_eq!(parse_pinyin(s), None, "{s:?}");
        }
    }

    #[test]
    fn zhuyin_forms() {
        assert_eq!(zy("ㄓㄨㄛ ˙ㄗ"), "zhuo1 zi5");
        assert_eq!(zy("ㄓㄨㄛ˙ㄗ"), "zhuo1 zi5");
        assert_eq!(zy("ㄓㄨㄛㄗ˙"), "zhuo1 zi5");
        assert_eq!(zy("ㄓㄨㄛˉ ㄗ˙"), "zhuo1 zi5");
        assert_eq!(zy("ㄨㄛˇㄇㄣ˙"), "wo3 men5");
        assert_eq!(zy("ㄇㄚ˙ ㄇㄚ"), "ma5 ma1");
        assert_eq!(zy("ㄋㄧˇㄏㄠˇ"), "ni3 hao3");
        assert_eq!(zy("ㄒㄧㄢ"), "xian1");
        assert_eq!(zy("ㄒㄧ ㄢ"), "xi1 an1");
        assert_eq!(zy("ㄒㄧㄤㄐㄧㄠ"), "xiang1 jiao1");
    }

    #[test]
    fn not_zhuyin() {
        // The second and third use 一 and 丨 in place of ㄧ.
        for s in ["", "ㄋ一ˇ", "ㄋ丨ˇ", "ㄅ", "ㄋㄧˇˇ", "ˇ", "ㄋㄧˇa", "ㄍㄧ", "˙"] {
            assert_eq!(parse_zhuyin(s), None, "{s:?}");
        }
    }

    #[test]
    fn either_script() {
        assert_eq!(parse_any("mǎi").unwrap().0, Script::Pinyin);
        assert_eq!(parse_any("ㄇㄞˇ").unwrap(), (Script::Zhuyin, parse_pinyin("mǎi").unwrap()));
        assert_eq!(parse_any("買"), None);
    }

    #[test]
    fn parts_of_a_syllable() {
        let f = |s: &str| {
            let y = Syl::new(s, 1).unwrap();
            (y.initial(), y.final_())
        };
        for (base, initial, fin) in [
            ("zhuang", "zh", "uang"),
            ("ju", "j", "ü"),
            ("xue", "x", "üe"),
            ("jiong", "j", "iong"),
            ("lü", "l", "ü"),
            ("yan", "", "ian"),
            ("yu", "", "ü"),
            ("yuan", "", "üan"),
            ("yi", "", "i"),
            ("ying", "", "ing"),
            ("ya", "", "ia"),
            ("you", "", "iu"),
            ("wu", "", "u"),
            ("wo", "", "uo"),
            ("wen", "", "un"),
            ("er", "", "er"),
            ("an", "", "an"),
            ("zhi", "zh", "i"),
            ("ren", "r", "en"),
        ] {
            assert_eq!(f(base), (initial, fin.to_string()), "{base}");
        }
        assert_eq!(Syl::new("zi", 5).unwrap().zhuyin_parts(), ("ㄗ".into(), Some('˙')));
        assert_eq!(Syl::new("zi", 5).unwrap().zhuyin(), "˙ㄗ");
        assert_eq!(Syl::new("ma", 1).unwrap().zhuyin_parts(), ("ㄇㄚ".into(), None));
        assert_eq!(Syl::new("ma", 6), None);
        assert_eq!(Syl::new("mb", 1), None);
    }
}
