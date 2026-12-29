use ts_kit::lang::keyboard::ROWS;
use ts_kit::lang::script::is_han;
use ts_kit::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Pinyin,
    Zhuyin,
}

pub const LETTERS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
pub const CHOICES: usize = 5;

pub fn keys(layout: Layout, s: &Syl) -> Vec<char> {
    if layout == Layout::Pinyin {
        return s.base.chars().map(|c| if c == 'ü' { 'v' } else { c }).collect();
    }
    let read = s.zhuyin();
    let (light, letters) = match read.strip_prefix('˙') {
        Some(rest) => (true, rest),
        None => (false, read.as_str()),
    };
    let marked = letters.ends_with(['ˊ', 'ˇ', 'ˋ']);
    let tone = if light { Some('˙') } else { (!marked).then_some(' ') };
    letters.chars().chain(tone).collect()
}

pub fn all_keys(layout: Layout, w: &Word) -> Vec<char> {
    w.syl.iter().flat_map(|s| keys(layout, s)).collect()
}

fn on_the_board(layout: Layout, c: char) -> bool {
    match layout {
        Layout::Pinyin => c.is_ascii_lowercase(),
        Layout::Zhuyin => c == ' ' || ROWS.iter().any(|r| r.iter().any(|k| k.zhuyin == c)),
    }
}

pub fn can_be_typed(w: &Word) -> bool {
    let fits = |l| all_keys(l, w).into_iter().all(|c| on_the_board(l, c));
    w.w.chars().all(is_han) && w.w.chars().count() == w.syl.len() && w.syl.len() <= 4 && fits(Layout::Pinyin) && fits(Layout::Zhuyin)
}

#[derive(Default)]
pub struct Alike(BTreeMap<String, Vec<String>>);

impl Alike {
    pub fn new(env: &Env) -> Alike {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for e in env.lex.iter().filter(|e| e.w.chars().all(is_han)) {
            let syl = env.lex.syllables(&Tok::new(&e.w));
            let typed: String = syl.iter().flat_map(|s| keys(Layout::Pinyin, s)).collect();
            let of = out.entry(typed).or_default();
            if !of.contains(&e.w) {
                of.push(e.w.clone());
            }
        }
        Alike(out)
    }

    pub fn of(&self, w: &Word) -> Vec<String> {
        let typed: String = all_keys(Layout::Pinyin, w).into_iter().collect();
        let mut out = self.0.get(&typed).cloned().unwrap_or_default();
        out.retain(|x| x.chars().count() == w.w.chars().count());
        match out.iter().position(|x| *x == w.w) {
            Some(i) if i >= CHOICES => out.swap(i, CHOICES - 1),
            Some(_) => {}
            None => out.insert(0, w.w.clone()),
        }
        out.truncate(CHOICES);
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Press {
    pub key: char,
    pub ms: u32,
    pub missed: bool,
}

pub fn a_minute(all: &[Press]) -> Option<u32> {
    let timed: Vec<u32> = all.iter().filter(|p| p.ms > 0).map(|p| p.ms).collect();
    let sum: u32 = timed.iter().sum();
    (timed.len() >= 8).then(|| 60_000 * timed.len() as u32 / sum.max(1))
}

pub fn to_practice(all: &[Press]) -> Vec<char> {
    const MOST: usize = 5;
    const SLOW: f32 = 1.6;
    let mut by: BTreeMap<char, (u32, u32, bool)> = BTreeMap::new();
    for p in all {
        let of = by.entry(p.key).or_default();
        of.0 += p.ms;
        of.1 += u32::from(p.ms > 0);
        of.2 |= p.missed;
    }
    let (sum, n) = by.values().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    let usual = sum as f32 / n.max(1) as f32;
    let mut out: Vec<(char, bool, f32)> = by.into_iter().map(|(c, (ms, n, missed))| (c, missed, ms as f32 / n.max(1) as f32)).collect();
    out.retain(|(_, missed, ms)| *missed || *ms > usual * SLOW);
    out.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.total_cmp(&a.2)));
    out.into_iter().map(|k| k.0).take(MOST).collect()
}
