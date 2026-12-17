//! Which items lie on which sheet. Every item of a sheet has exactly one partner there.

use ts_kit::packs::{QaItem, QaKind};
use ts_kit::prelude::*;

/// Sheets in a round.
pub const SHEETS: usize = 3;

/// What the two columns hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Meanings,
    Zhuyin,
    Answers,
}

impl Mode {
    /// Pairs on one sheet.
    pub fn size(self) -> usize {
        if self == Mode::Answers { 4 } else { 5 }
    }
    pub fn name(self) -> &'static str {
        match self {
            Mode::Meanings => "meanings",
            Mode::Zhuyin => "zhuyin",
            Mode::Answers => "answers",
        }
    }
}

/// One pair. A word is kept whole, because it can come from the dictionary. A question is
/// looked up by its id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pair {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub w: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub zy: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub en: String,
}

impl Pair {
    pub fn new(w: &Word) -> Pair {
        Pair { id: w.id.clone(), w: w.w.clone(), zy: w.zy.clone(), en: w.en.clone() }
    }
    pub fn syl(&self) -> Vec<Syl> {
        ts_kit::lang::syllable::parse_zhuyin(&self.zy).unwrap_or_default()
    }
}

/// Two words may lie on one sheet: neither the meaning nor the reading of one fits the other.
fn apart(a: &Word, b: &Word) -> bool {
    a.w != b.w && a.syl != b.syl && !pick::same_meaning(&a.en, &b.en)
}

/// Two questions may lie on one sheet: the answer to one does not answer the other.
pub fn answers_apart(a: &QaItem, b: &QaItem) -> bool {
    let fits = |q: &QaItem, of: &QaItem| {
        let said = ts_kit::packs::bare(&of.show);
        q.accept.iter().any(|x| ts_kit::packs::strip(x) == said)
    };
    !fits(a, b) && !fits(b, a)
}

/// Takes `n` items that go together on one sheet out of the pool.
fn take<T: Clone>(pool: &mut Vec<T>, start: Vec<T>, n: usize, apart: impl Fn(&T, &T) -> bool) -> Vec<T> {
    let mut out = start;
    let mut i = 0;
    while i < pool.len() && out.len() < n {
        if out.iter().all(|o| apart(o, &pool[i])) {
            out.push(pool.remove(i));
        } else {
            i += 1;
        }
    }
    out
}

/// The sheets of a round of words, easier words first. With zhuyin, every sheet has words that
/// sound nearly alike.
pub fn words<M: 'static>(cx: &mut Cx<M>, mode: Mode) -> Vec<Vec<Pair>> {
    let env = cx.env.clone();
    let mut pool = pick::words(cx, SHEETS * mode.size() + 5, |_| true);
    if let Some(w) = env.words.first().filter(|_| pool.len() < SHEETS * mode.size()) {
        let more = pick::others(&mut cx.rng, &env, w, 30);
        pool.extend(more.into_iter().filter(|o| env.word(&o.w).is_none()));
    }
    pool.sort_by_key(|w| w.level);
    let mut out = Vec::new();
    for _ in 0..SHEETS {
        let mut first = Vec::new();
        if mode == Mode::Zhuyin && !pool.is_empty() {
            let w = pool.remove(0);
            let near = pick::confusable(&mut cx.rng, &env, &w, 8).into_iter().find(|o| apart(&w, o) && !used(&out, o));
            first.extend(near);
            first.push(w);
            pool.retain(|o| first.iter().all(|f| f.w != o.w));
        }
        let sheet = take(&mut pool, first, mode.size(), apart);
        if sheet.len() >= 3 {
            out.push(sheet.iter().map(Pair::new).collect());
        }
    }
    out
}

fn used(sheets: &[Vec<Pair>], w: &Word) -> bool {
    sheets.iter().flatten().any(|p| p.w == w.w)
}

/// The sheets of a round of questions. Questions that went wrong last time come first, then
/// new ones. Within the round, questions with 嗎 come before questions with a question word.
pub fn questions<M: 'static>(cx: &mut Cx<M>, all: &[QaItem]) -> Vec<Vec<Pair>> {
    let mut past: BTreeMap<String, bool> = BTreeMap::new();
    for r in cx.store.log().iter().filter(|r| r.applet == cx.env.meta.slug) {
        if let Some(c) = r.correct {
            past.insert(r.item_id.clone(), c);
        }
    }
    let mut pool: Vec<(u8, u64, &QaItem)> = all
        .iter()
        .map(|q| {
            let rank = match past.get(&q.id) {
                Some(false) => 0,
                None => 1,
                Some(true) => 2,
            };
            (rank, cx.rng.next_u64(), q)
        })
        .collect();
    pool.sort_by_key(|(a, b, _)| (*a, *b));
    let mut pool: Vec<&QaItem> = pool.into_iter().take(SHEETS * Mode::Answers.size()).map(|(_, _, q)| q).collect();
    pool.sort_by_key(|q| match q.kind {
        QaKind::Ma => 0,
        QaKind::ANotA => 1,
        QaKind::Wh => 2,
    });
    let mut out = Vec::new();
    for _ in 0..SHEETS {
        let sheet = take(&mut pool, vec![], Mode::Answers.size(), |a, b| answers_apart(a, b));
        if sheet.len() >= 3 {
            out.push(sheet.iter().map(|q| Pair { id: q.id.clone(), ..Pair::default() }).collect());
        }
    }
    out
}
