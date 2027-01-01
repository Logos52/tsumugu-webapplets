use std::collections::HashMap;
use ts_packs::CheckerPack;

pub(crate) type Classes = u128;

const UNKNOWN_COST: u32 = 90;
const PLAIN_COST: u32 = 45;
const LONGEST: usize = 7;
const FULL: usize = 200;
const DIGITS: &str = "一二三四五六七八九十百千萬零〇";

#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub classes: Classes,
    cost: u32,
}

#[derive(Debug, Default)]
pub(crate) struct Words {
    names: Vec<String>,
    of: HashMap<String, Entry>,
    same: HashMap<char, char>,
}

#[derive(Clone, Debug)]
pub(crate) struct Token {
    pub w: String,
    pub start: usize,
    pub end: usize,
    pub classes: Classes,
    pub stop: bool,
    pub last: bool,
}

const SAID: Classes = 32;
const AUTO: [&str; 6] = ["mark", "odd", "latin", "one", "digit", "said"];

impl Words {
    pub fn new(pack: &CheckerPack) -> Result<Self, String> {
        let mut words = Words { names: AUTO.map(String::from).to_vec(), ..Words::default() };
        let mut pair = pack.same.chars();
        while let (Some(a), Some(b)) = (pair.next(), pair.next()) {
            words.same.insert(a, b);
        }
        let mut cost = PLAIN_COST;
        let mut classes = 0;
        for piece in pack.words.split_whitespace() {
            if let Some((name, n)) = piece.split_once(':') {
                classes = if name == "x" { 0 } else { words.add_class(name)? };
                cost = n.parse().map_err(|_| format!("{piece}: no cost"))?;
            } else {
                let w = words.normal(piece);
                words.of.insert(w, Entry { classes, cost });
            }
        }
        for class in &pack.classes {
            words.add_class(&class.name)?;
        }
        let mut by_hand: HashMap<String, Classes> = HashMap::new();
        for class in &pack.classes {
            let mut mask = words.add_class(&class.name)?;
            for name in class.of.split_whitespace() {
                mask |= words.class(name).ok_or_else(|| format!("{}: no class {name}", class.name))?;
            }
            for w in class.words.split_whitespace() {
                *by_hand.entry(words.normal(w)).or_default() |= mask;
            }
        }
        for (w, classes) in by_hand {
            let cost = words.of.get(&w).map_or(PLAIN_COST, |e| e.cost.min(PLAIN_COST));
            words.of.insert(w, Entry { classes, cost });
        }
        let said = pack.rules.iter().flat_map(|r| r.find.iter().chain(&r.not)).chain(pack.parts.iter().map(|p| &p.find));
        let said: String = said.map(|p| format!("{p} ")).collect();
        for w in said.split(|c| kind(c) != Kind::Han).filter(|w| w.chars().count() == 1) {
            if let Some(e) = words.of.get_mut(w).filter(|e| e.classes == 0) {
                e.classes = SAID;
            }
        }
        Ok(words)
    }

    fn add_class(&mut self, name: &str) -> Result<Classes, String> {
        if let Some(mask) = self.class(name) {
            return Ok(mask);
        }
        if self.names.len() == 128 {
            return Err(format!("{name}: more than 128 classes"));
        }
        self.names.push(name.to_string());
        Ok(1 << (self.names.len() - 1))
    }

    pub fn class(&self, name: &str) -> Option<Classes> {
        self.names.iter().position(|n| n == name).map(|i| 1 << i)
    }

    pub fn contains(&self, w: &str) -> bool {
        self.of.contains_key(w)
    }

    pub fn normal(&self, text: &str) -> String {
        text.chars().map(|c| self.same.get(&c).copied().unwrap_or(c)).collect()
    }

    pub fn split(&self, text: &str) -> Vec<String> {
        self.sentences(text).into_iter().flatten().map(|t| t.w).collect()
    }

    pub fn sentences(&self, text: &str) -> Vec<Vec<Token>> {
        let chars: Vec<char> = self.normal(text).chars().collect();
        let mut out = Vec::new();
        let mut now = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let kind = kind(chars[i]);
            let mut end = i + 1;
            while end < chars.len() && kind != Kind::Mark && self::kind(chars[end]) == kind {
                end += 1;
            }
            match kind {
                Kind::Space => {
                    if chars[i..end].contains(&'\n') && !now.is_empty() {
                        out.push(std::mem::take(&mut now));
                    }
                }
                Kind::Han => self.cut(&chars, i, end, &mut now),
                Kind::Mark => {
                    let ascii = matches!(chars[i], '.' | '!' | '?' | '．' | '｡')
                        && !chars.get(end).is_some_and(|c| c.is_alphanumeric() && !is_han(*c));
                    let last = ascii || matches!(chars[i], '。' | '！' | '？');
                    let w = match chars[i] {
                        '.' | '．' | '｡' if last => '。',
                        '!' => '！',
                        '?' => '？',
                        ',' => '，',
                        c => c,
                    };
                    now.push(Token { w: w.to_string(), start: i, end, classes: 1, stop: chars[i] != '、', last });
                    if last && !chars.get(end).is_some_and(|c| matches!(c, '。' | '！' | '？' | '.' | '!' | '?' | '」' | '』' | '”'))
                    {
                        out.push(std::mem::take(&mut now));
                    }
                }
                Kind::Latin | Kind::Digit => {
                    let name = if kind == Kind::Latin { "latin" } else { "num" };
                    now.push(Token {
                        w: chars[i..end].iter().collect(),
                        start: i,
                        end,
                        classes: self.class(name).unwrap_or(0) | if kind == Kind::Digit { 16 } else { 0 },
                        stop: false,
                        last: false,
                    });
                }
            }
            if now.len() >= FULL {
                out.push(std::mem::take(&mut now));
            }
            i = end;
        }
        if !now.is_empty() {
            out.push(now);
        }
        out
    }

    fn cut(&self, chars: &[char], from: usize, to: usize, out: &mut Vec<Token>) {
        let n = to - from;
        let text: String = chars[from..to].iter().collect();
        let at: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
        let mut best = vec![(u32::MAX, 0, None); n + 1];
        best[0].0 = 0;
        for j in 1..=n {
            for i in j.saturating_sub(LONGEST)..j {
                let entry = self.of.get(&text[at[i]..at[j]]).copied();
                let cost = match entry {
                    Some(e) => e.cost,
                    None if j - i == 1 => UNKNOWN_COST,
                    None => continue,
                };
                let sum = best[i].0.saturating_add(cost);
                if sum < best[j].0 {
                    best[j] = (sum, i, entry);
                }
            }
        }
        let mut cuts = Vec::new();
        let mut j = n;
        while j > 0 {
            let (_, i, entry) = best[j];
            let mut classes = entry.map_or(0, |e| e.classes);
            if j - i == 1 {
                classes |= 8;
                if entry.is_none_or(|e| e.classes == 0) {
                    classes |= 2;
                }
            }
            cuts.push(Token { w: text[at[i]..at[j]].to_string(), start: from + i, end: from + j, classes, stop: false, last: false });
            j = i;
        }
        let num = self.class("num").unwrap_or(0);
        let digits = |t: &Token| t.classes & num != 0 && t.w.chars().all(|c| DIGITS.contains(c));
        for t in cuts.into_iter().rev() {
            match out.last_mut() {
                Some(before) if before.end == t.start && digits(before) && digits(&t) => {
                    before.w.push_str(&t.w);
                    before.end = t.end;
                    before.classes &= !8;
                }
                _ => out.push(t),
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Space,
    Han,
    Latin,
    Digit,
    Mark,
}

fn is_han(c: char) -> bool {
    ('\u{3400}'..='\u{9fff}').contains(&c) || c == '〇'
}

fn kind(c: char) -> Kind {
    if c.is_whitespace() {
        Kind::Space
    } else if is_han(c) {
        Kind::Han
    } else if c.is_numeric() {
        Kind::Digit
    } else if c.is_alphabetic() {
        Kind::Latin
    } else {
        Kind::Mark
    }
}
