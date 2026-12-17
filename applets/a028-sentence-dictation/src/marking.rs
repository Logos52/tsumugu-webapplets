//! Marks a dictation character by character. An answer may be in characters, in zhuyin, or
//! in both.

use ts_kit::lang::script::is_han;
use ts_kit::lang::syllable::parse_any;
use ts_kit::packs::PUNCT;
use ts_kit::prelude::*;

/// One character of the sentence.
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub c: char,
    /// The dictionary reading.
    pub syl: Option<Syl>,
    /// The tone it has in this sentence, after tone changes.
    pub spoken: u8,
    /// The word it belongs to, as an index into the sentence.
    pub word: usize,
}

/// One thing the learner wrote.
#[derive(Clone, Debug, PartialEq)]
pub enum Got {
    Char(char),
    Syl(Syl),
    /// Letters that are no syllable.
    Other(String),
}

impl Got {
    pub fn text(&self) -> String {
        match self {
            Got::Char(c) => c.to_string(),
            Got::Syl(s) => s.zhuyin(),
            Got::Other(s) => s.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Right,
    /// The right syllable in another tone.
    Tone,
    /// Another character with the same sound.
    Homophone,
    /// Something else.
    Character,
    Missing,
    Extra,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Right => "right",
            Kind::Tone => "tone",
            Kind::Homophone => "homophone",
            Kind::Character => "character",
            Kind::Missing => "missing",
            Kind::Extra => "extra",
        }
    }
    fn cost(self) -> usize {
        match self {
            Kind::Right => 0,
            Kind::Homophone => 1,
            Kind::Tone => 2,
            Kind::Character => 4,
            Kind::Missing | Kind::Extra => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub want: Option<Want>,
    pub got: Option<Got>,
    pub kind: Kind,
}

/// Readings of single characters, taken from the words of the dictionary.
pub type Readings = BTreeMap<char, Vec<Syl>>;

pub fn readings(env: &Env) -> Readings {
    let mut out = Readings::new();
    for e in env.lex.iter() {
        let syl = env.lex.syllables(&Tok::new(&e.w));
        let han: Vec<char> = e.w.chars().filter(|c| is_han(*c)).collect();
        if han.len() != syl.len() {
            continue;
        }
        for (c, s) in han.into_iter().zip(syl) {
            let all = out.entry(c).or_default();
            if !all.contains(&s) {
                all.push(s);
            }
        }
    }
    out
}

/// The characters of a sentence with their readings.
pub fn wants(env: &Env, toks: &[Tok]) -> Vec<Want> {
    let mut spoken = env.spoken(toks).into_iter();
    let mut out = Vec::new();
    for (word, t) in toks.iter().enumerate().filter(|(_, t)| !t.is_punct()) {
        let syl = env.lex.syllables(t);
        let tones: Vec<u8> = spoken.by_ref().take(syl.len()).map(|s| s.spoken).collect();
        let han: Vec<char> = t.w.chars().filter(|c| is_han(*c)).collect();
        let fits = han.len() == syl.len();
        for (i, c) in han.into_iter().enumerate() {
            let syl = syl.get(i).filter(|_| fits).cloned();
            out.push(Want { c, spoken: tones.get(i).copied().unwrap_or_default(), syl, word });
        }
    }
    out
}

/// Splits an answer into characters and syllables. Punctuation and spaces do not count.
pub fn gots(text: &str) -> Vec<Got> {
    let mut out = Vec::new();
    let mut letters = String::new();
    let flush = |letters: &mut String, out: &mut Vec<Got>| {
        for part in std::mem::take(letters).split_whitespace() {
            let digits = part.chars().map(numeral).collect::<Option<Vec<char>>>();
            match (digits, parse_any(part)) {
                (Some(d), _) => out.extend(d.into_iter().map(Got::Char)),
                (None, Some((_, syl))) => out.extend(syl.into_iter().map(Got::Syl)),
                (None, None) => out.push(Got::Other(part.into())),
            }
        }
    };
    for c in text.chars() {
        if is_han(c) {
            flush(&mut letters, &mut out);
            out.push(Got::Char(c));
        } else {
            letters.push(if PUNCT.contains(c) { ' ' } else { c });
        }
    }
    flush(&mut letters, &mut out);
    out
}

/// 7 may stand for 七.
fn numeral(c: char) -> Option<char> {
    let n = c.to_digit(10).or_else(|| (c as u32).checked_sub('０' as u32).filter(|n| *n < 10))?;
    "〇一二三四五六七八九".chars().nth(n as usize)
}

/// Two forms of one character, or two characters that nobody can tell apart by ear and that
/// both make sense in the same place.
fn same(a: char, b: char) -> bool {
    const GROUPS: [&str; 8] = ["他她它牠", "你妳", "台臺", "裡裏", "著着", "為爲", "麵麪", "床牀"];
    a == b || GROUPS.iter().any(|g| g.contains(a) && g.contains(b))
}

/// Compares one written thing with one character of the sentence.
pub fn kind(want: &Want, got: &Got, known: &Readings) -> Kind {
    let one;
    let sounds: &[Syl] = match got {
        Got::Char(c) if same(*c, want.c) => return Kind::Right,
        Got::Char(c) => known.get(c).map_or(&[], Vec::as_slice),
        Got::Syl(s) => {
            one = [s.clone()];
            &one
        }
        Got::Other(_) => &[],
    };
    let Some(w) = &want.syl else { return Kind::Character };
    // A learner who writes the tone as it sounds in the sentence has heard it right.
    let heard = |s: &Syl| s.same_sound(w) || (s.base == w.base && s.tone == want.spoken);
    match got {
        Got::Syl(s) if heard(s) => Kind::Right,
        Got::Char(_) if sounds.iter().any(|s| s.same_sound(w)) => Kind::Homophone,
        _ if sounds.iter().any(|s| s.base == w.base) => Kind::Tone,
        _ => Kind::Character,
    }
}

/// The marks for a whole answer, in the order of the sentence.
pub fn mark(want: &[Want], got: &[Got], known: &Readings) -> Vec<Mark> {
    let (n, m) = (want.len(), got.len());
    let gap = Kind::Missing.cost();
    let kinds: Vec<Vec<Kind>> = want.iter().map(|w| got.iter().map(|g| kind(w, g, known)).collect()).collect();
    // cost[i][j] is the cost of everything after the first i characters and j written things.
    let mut cost = vec![vec![0; m + 1]; n + 1];
    for i in (0..=n).rev() {
        for j in (0..=m).rev() {
            cost[i][j] = match (i == n, j == m) {
                (true, _) => (m - j) * gap,
                (_, true) => (n - i) * gap,
                _ => (cost[i + 1][j + 1] + kinds[i][j].cost()).min(cost[i + 1][j] + gap).min(cost[i][j + 1] + gap),
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < n || j < m {
        if i < n && j < m && cost[i][j] == cost[i + 1][j + 1] + kinds[i][j].cost() {
            out.push(Mark { want: Some(want[i].clone()), got: Some(got[j].clone()), kind: kinds[i][j] });
            (i, j) = (i + 1, j + 1);
        } else if i < n && cost[i][j] == cost[i + 1][j] + gap {
            out.push(Mark { want: Some(want[i].clone()), got: None, kind: Kind::Missing });
            i += 1;
        } else {
            out.push(Mark { want: None, got: Some(got[j].clone()), kind: Kind::Extra });
            j += 1;
        }
    }
    out
}

/// Mistakes by kind. Missing and extra characters count as wrong characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    pub of: u32,
    pub right: u32,
    pub characters: u32,
    pub tones: u32,
    pub homophones: u32,
}

impl Count {
    pub fn new(marks: &[Mark]) -> Count {
        let n = |k: Kind| marks.iter().filter(|m| m.kind == k).count() as u32;
        Count {
            of: marks.iter().filter(|m| m.want.is_some()).count() as u32,
            right: n(Kind::Right),
            characters: n(Kind::Character) + n(Kind::Missing) + n(Kind::Extra),
            tones: n(Kind::Tone),
            homophones: n(Kind::Homophone),
        }
    }
    pub fn add(&mut self, o: Count) {
        self.of += o.of;
        self.right += o.right;
        self.characters += o.characters;
        self.tones += o.tones;
        self.homophones += o.homophones;
    }
    pub fn mistakes(&self) -> u32 {
        self.characters + self.tones + self.homophones
    }
}
