use crate::script::is_han;
use crate::syllable::{Syl, parse_any};
use ts_packs::{LexEntry, PUNCT, Tok};

#[derive(Clone, Debug, Default)]
pub struct Lexicon {
    entries: Vec<LexEntry>,

    longest: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seg {
    pub w: String,

    pub start: usize,

    pub known: bool,

    pub punct: bool,
}

type Atom = std::ops::Range<usize>;

impl Lexicon {
    pub fn new(mut entries: Vec<LexEntry>) -> Self {
        entries.sort_by(|a, b| a.w.cmp(&b.w));
        entries.dedup_by(|later, first| later.w == first.w);
        let longest = entries.iter().map(|e| e.w.chars().count()).max().unwrap_or(0);
        Lexicon { entries, longest }
    }

    pub fn get(&self, w: &str) -> Option<&LexEntry> {
        self.entries.binary_search_by(|e| e.w.as_str().cmp(w)).ok().map(|i| &self.entries[i])
    }

    pub fn contains(&self, w: &str) -> bool {
        self.get(w).is_some()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, LexEntry> {
        self.entries.iter()
    }

    pub fn segment(&self, text: &str) -> Vec<Seg> {
        let chars: Vec<char> = text.chars().collect();
        let mut out = Vec::new();
        let mut atoms: Vec<Atom> = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            let mut end = i + 1;
            if is_mark(c) {
                self.cut(&chars, &std::mem::take(&mut atoms), &mut out);
                if !c.is_whitespace() {
                    while chars.get(end) == Some(&c) {
                        end += 1;
                    }
                    let w = chars[i..end].iter().collect();
                    out.push(Seg { w, start: i, known: false, punct: true });
                }
            } else {
                while is_run(c) && end < chars.len() && continues_run(&chars, end) {
                    end += 1;
                }
                atoms.push(i..end);
            }
            i = end;
        }
        self.cut(&chars, &atoms, &mut out);
        out
    }

    fn cut(&self, chars: &[char], atoms: &[Atom], out: &mut Vec<Seg>) {
        let seg = |range: &[Atom]| {
            let span = range[0].start..range[range.len() - 1].end;
            let w: String = chars[span.clone()].iter().collect();
            let known = self.contains(&w);
            Seg { w, start: span.start, known, punct: false }
        };
        let most = self.longest.max(1);
        let mut forward = Vec::new();
        let mut rest = atoms;
        while !rest.is_empty() {
            let (n, found) = (1..=most.min(rest.len()))
                .rev()
                .map(|n| (n, seg(&rest[..n])))
                .find(|(n, s)| s.known || *n == 1)
                .unwrap_or_else(|| (1, seg(&rest[..1])));
            forward.push(found);
            rest = &rest[n..];
        }
        let mut backward = Vec::new();
        let mut rest = atoms;
        while !rest.is_empty() {
            let len = rest.len();
            let (n, found) = (1..=most.min(len))
                .rev()
                .map(|n| (n, seg(&rest[len - n..])))
                .find(|(n, s)| s.known || *n == 1)
                .unwrap_or_else(|| (1, seg(&rest[len - 1..])));
            backward.push(found);
            rest = &rest[..len - n];
        }
        backward.reverse();
        let score = |v: &[Seg]| (v.len(), v.iter().filter(|s| s.w.chars().count() == 1).count());
        out.extend(if score(&forward) < score(&backward) { forward } else { backward });
    }

    pub fn syllables(&self, tok: &Tok) -> Vec<Syl> {
        let own = read(&tok.w, tok.zy.as_deref(), tok.py.as_deref());
        if let Some(syls) = own.or_else(|| self.entry_reading(&tok.w)) {
            return syls;
        }
        let pieces = self.segment(&tok.w);
        pieces.iter().map(|p| self.entry_reading(&p.w)).collect::<Option<Vec<_>>>().map(|v| v.concat()).unwrap_or_default()
    }

    fn entry_reading(&self, w: &str) -> Option<Vec<Syl>> {
        self.get(w).and_then(|e| read(w, Some(&e.zy), Some(&e.py)))
    }

    pub fn words_for_sandhi(&self, toks: &[Tok]) -> Vec<(String, Vec<Syl>)> {
        toks.iter()
            .map(|t| {
                let syls = if t.is_punct() { Vec::new() } else { self.syllables(t) };
                (t.w.clone(), syls)
            })
            .collect()
    }
}

fn read(w: &str, zy: Option<&str>, py: Option<&str>) -> Option<Vec<Syl>> {
    let usable = |r: &str| parse_reading(w, r).filter(|syls| !syls.is_empty());
    zy.and_then(usable).or_else(|| py.and_then(usable))
}

pub fn parse_reading(w: &str, reading: &str) -> Option<Vec<Syl>> {
    let parts: Vec<&str> = reading.split_whitespace().filter(|p| !w.contains(p)).collect();
    if parts.is_empty() {
        return (!reading.trim().is_empty()).then(Vec::new);
    }
    parse_any(&parts.join(" ")).map(|(_, syls)| syls)
}

fn is_mark(c: char) -> bool {
    PUNCT.contains(c) || !(c.is_alphanumeric() || is_han(c))
}

fn is_run(c: char) -> bool {
    c.is_alphanumeric() && !is_han(c)
}

fn continues_run(chars: &[char], at: usize) -> bool {
    let in_number = matches!(chars[at], '.' | ':') && chars[at - 1].is_ascii_digit() && chars.get(at + 1).is_some_and(char::is_ascii_digit);
    is_run(chars[at]) || in_number
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandhi;

    fn entry(w: &str, zy: &str) -> LexEntry {
        LexEntry { w: w.into(), zy: zy.into(), ..LexEntry::default() }
    }

    fn lexicon() -> Lexicon {
        Lexicon::new(vec![
            entry("我", "ㄨㄛˇ"),
            entry("很", "ㄏㄣˇ"),
            entry("好", "ㄏㄠˇ"),
            entry("在", "ㄗㄞˋ"),
            entry("研究", "ㄧㄢˊ ㄐㄧㄡ"),
            entry("研究生", "ㄧㄢˊ ㄐㄧㄡ ㄕㄥ"),
            entry("生命", "ㄕㄥ ㄇㄧㄥˋ"),
            entry("命", "ㄇㄧㄥˋ"),
            entry("展覽", "ㄓㄢˇ ㄌㄢˇ"),
            entry("展覽館", "ㄓㄢˇ ㄌㄢˇ ㄍㄨㄢˇ"),
            entry("館", "ㄍㄨㄢˇ"),
            entry("長", "ㄔㄤˊ"),
            entry("圖書館", "ㄊㄨˊ ㄕㄨ ㄍㄨㄢˇ"),
            entry("T恤", "T ㄒㄩˋ"),
            entry("買", "ㄇㄞˇ"),
            entry("好", "ㄏㄠˋ"),
        ])
    }

    fn cut(s: &str) -> String {
        lexicon().segment(s).iter().map(|s| s.w.as_str()).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn lookup() {
        let l = lexicon();
        assert_eq!(l.len(), 15);
        assert!(l.contains("研究生") && !l.contains("研"));

        assert_eq!(l.get("好").unwrap().zy, "ㄏㄠˇ");
        assert!(l.iter().zip(l.iter().skip(1)).all(|(a, b)| a.w < b.w));
    }

    #[test]
    fn segments_by_the_better_direction() {
        assert_eq!(cut("研究生命"), "研究|生命");
        assert_eq!(cut("我在展覽館"), "我|在|展覽館");
        assert_eq!(cut(""), "");
    }

    #[test]
    fn segments_marks_numbers_and_letters() {
        assert_eq!(cut("我很好，OK？"), "我|很|好|，|OK|？");
        assert_eq!(cut("我買T恤……"), "我|買|T恤|……");
        assert_eq!(cut("7:30 在圖書館"), "7:30|在|圖書館");
        assert_eq!(cut("3.5好."), "3.5|好|.");

        assert_eq!(cut("AT恤"), "AT|恤");
        let l = lexicon();
        let s = l.segment("我 貓。");
        assert_eq!(s[1], Seg { w: "貓".into(), start: 2, known: false, punct: false });
        assert_eq!(s[2], Seg { w: "。".into(), start: 3, known: false, punct: true });
        assert!(s[0].known);
    }

    #[test]
    fn readings() {
        let l = lexicon();
        let read = |t: &Tok| l.syllables(t).iter().map(Syl::pinyin_number).collect::<Vec<_>>().join(" ");
        assert_eq!(read(&Tok::new("圖書館")), "tu2 shu1 guan3");
        let grown = Tok { w: "長".into(), zy: Some("ㄓㄤˇ".into()), ..Tok::default() };
        assert_eq!(read(&grown), "zhang3");
        let grown = Tok { w: "長".into(), py: Some("zhǎng".into()), ..Tok::default() };
        assert_eq!(read(&grown), "zhang3");
        assert_eq!(read(&Tok::new("長")), "chang2");
        assert_eq!(read(&Tok::new("很好")), "hen3 hao3");
        assert_eq!(read(&Tok::new("展覽館長")), "zhan3 lan3 guan3 chang2");
        assert_eq!(read(&Tok::new("貓館")), "");
        assert_eq!(read(&Tok::new("T恤")), "xu4");
        assert_eq!(parse_reading("KTV", "KTV"), Some(vec![]));
        assert_eq!(parse_reading("我", ""), None);
        assert_eq!(parse_reading("我", "ㄨㄛˇ?"), None);
    }

    #[test]
    fn from_words_to_spoken_tones() {
        let toks: Vec<Tok> = ["我", "很", "好", "，", "我", "在"].map(Tok::new).into();
        let words = lexicon().words_for_sandhi(&toks);
        assert_eq!(words[3], ("，".to_string(), vec![]));
        let tones: Vec<u8> = sandhi::apply(&words).iter().map(|s| s.spoken).collect();
        assert_eq!(tones, [3, 2, 3, 3, 4]);
    }
}
