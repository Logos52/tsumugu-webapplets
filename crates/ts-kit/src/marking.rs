use ts_core::lang::script::is_han;
use ts_core::lang::syllable::{Script, parse_any, parse_pinyin_like};
use ts_core::packs::PUNCT;
use ts_core::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub c: char,
    pub syl: Option<Syl>,
    pub spoken: u8,
    pub word: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Got {
    Char(char),
    Syl { syl: Syl, script: Script, toned: bool },
    Other(String),
}

impl Got {
    pub fn text(&self) -> String {
        match self {
            Got::Char(c) => c.to_string(),
            Got::Syl { syl, script: Script::Zhuyin, .. } => syl.zhuyin(),
            Got::Syl { syl, .. } => syl.pinyin(),
            Got::Other(s) => s.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Right,
    Tone,
    Homophone,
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

pub fn gots(text: &str, want: &[Want]) -> Vec<Got> {
    let syl = |script: Script| move |syl: Syl| Got::Syl { toned: script == Script::Zhuyin || syl.tone != 5, syl, script };
    let plain: String = text.chars().map(|c| if PUNCT.contains(c) { ' ' } else { c }).collect();
    let like: Option<Vec<Syl>> = want.iter().map(|w| w.syl.clone()).collect();
    let latin = plain.chars().any(char::is_alphabetic) && !plain.chars().any(|c| is_han(c) || ('\u{3100}'..='\u{312f}').contains(&c));
    if let Some(all) = like.filter(|_| latin).and_then(|like| parse_pinyin_like(&plain, &like)) {
        return all.into_iter().map(syl(Script::Pinyin)).collect();
    }
    let mut out = Vec::new();
    let mut letters = String::new();
    let flush = |letters: &mut String, out: &mut Vec<Got>| {
        for part in std::mem::take(letters).split_whitespace() {
            let digits = part.chars().map(numeral).collect::<Option<Vec<char>>>();
            match (digits, parse_any(part)) {
                (Some(d), _) => out.extend(d.into_iter().map(Got::Char)),
                (None, Some((script, all))) => out.extend(all.into_iter().map(syl(script))),
                (None, None) => out.push(Got::Other(part.into())),
            }
        }
    };
    for c in plain.chars() {
        if is_han(c) {
            flush(&mut letters, &mut out);
            out.push(Got::Char(c));
        } else {
            letters.push(c);
        }
    }
    flush(&mut letters, &mut out);
    out
}

fn numeral(c: char) -> Option<char> {
    let n = c.to_digit(10).or_else(|| (c as u32).checked_sub('０' as u32).filter(|n| *n < 10))?;
    "〇一二三四五六七八九".chars().nth(n as usize)
}

fn same(a: char, b: char) -> bool {
    const GROUPS: [&str; 8] = ["他她它牠", "你妳", "台臺", "裡裏", "著着", "為爲", "麵麪", "床牀"];
    a == b || GROUPS.iter().any(|g| g.contains(a) && g.contains(b))
}

pub fn kind(want: &Want, got: &Got, known: &Readings) -> Kind {
    let Some(w) = &want.syl else {
        return if matches!(got, Got::Char(c) if same(*c, want.c)) { Kind::Right } else { Kind::Character };
    };
    match got {
        Got::Char(c) if same(*c, want.c) => Kind::Right,
        Got::Char(c) => {
            let sounds = known.get(c).map_or(&[][..], Vec::as_slice);
            match sounds {
                s if s.iter().any(|s| s.same_sound(w)) => Kind::Homophone,
                s if s.iter().any(|s| s.base == w.base) => Kind::Tone,
                _ => Kind::Character,
            }
        }
        Got::Syl { syl, toned, .. } if syl.base == w.base => {
            let heard = !toned || syl.same_sound(w) || syl.tone == want.spoken;
            if heard { Kind::Right } else { Kind::Tone }
        }
        Got::Syl { .. } | Got::Other(_) => Kind::Character,
    }
}

pub fn mark(want: &[Want], got: &[Got], known: &Readings) -> Vec<Mark> {
    let (n, m) = (want.len(), got.len());
    let gap = Kind::Missing.cost();
    let kinds: Vec<Vec<Kind>> = want.iter().map(|w| got.iter().map(|g| kind(w, g, known)).collect()).collect();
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

pub type At = (usize, usize);

pub struct Finder {
    known: Readings,
    long: BTreeSet<Vec<char>>,
}

impl Finder {
    pub fn new<'a>(env: &Env, every: impl Iterator<Item = &'a Tok>) -> Finder {
        let long = every.map(|t| t.w.chars().collect::<Vec<char>>()).filter(|w| w.len() > 1).collect();
        Finder { known: readings(env), long }
    }

    pub fn exact(&self, want: &[Want], typed: &str) -> bool {
        !typed.trim().is_empty() && mark(want, &gots(typed, want), &self.known).iter().all(|m| m.kind == Kind::Right)
    }

    pub fn found(&self, lines: &[Vec<Want>], typed: &str) -> BTreeSet<At> {
        let all: Vec<Want> = lines.iter().flatten().cloned().collect();
        let typed = gots(typed, &all);
        let within = self.within(&typed);
        let heard = |w: &Want, g| kind(w, g, &self.known) == Kind::Right;
        let mut used = vec![false; typed.len()];
        let mut words: Vec<(At, Vec<&Want>)> = vec![];
        for (l, line) in lines.iter().enumerate() {
            for w in line {
                match words.last_mut() {
                    Some((at, of)) if *at == (l, w.word) => of.push(w),
                    _ => words.push(((l, w.word), vec![w])),
                }
            }
        }
        let mut longest_first: Vec<usize> = (0..words.len()).collect();
        longest_first.sort_by_cached_key(|i| std::cmp::Reverse(words[*i].1.len()));
        let mut found = BTreeSet::new();
        for (at, of) in longest_first.into_iter().map(|i| &words[i]) {
            let n = of.len();
            let here = |j: &usize| (n > 1 || !within[*j]) && (0..n).all(|k| !used[j + k] && heard(of[k], &typed[j + k]));
            let place = (0..(typed.len() + 1).saturating_sub(n)).find(here);
            if let Some(j) = place {
                used[j..j + n].fill(true);
                found.insert(*at);
            }
        }
        found
    }

    fn within(&self, gots: &[Got]) -> Vec<bool> {
        let most = self.long.iter().map(Vec::len).max().unwrap_or(1);
        let mut out = vec![false; gots.len()];
        let mut at = 0;
        while at < gots.len() {
            let run: Vec<char> = gots[at..].iter().take(most).map_while(|g| if let Got::Char(c) = g { Some(*c) } else { None }).collect();
            let n = (2..=run.len()).rev().find(|n| self.long.contains(&run[..*n])).unwrap_or(1);
            out[at..at + n].fill(n > 1);
            at += n;
        }
        out
    }
}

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
    pub fn mistakes(&self) -> u32 {
        self.characters + self.tones + self.homophones
    }
}
