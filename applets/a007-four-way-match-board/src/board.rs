//! The board: sixteen tiles of four words, and what happens when two of them are joined.
//!
//! Two words of a board may sound exactly the same, like 是 and 事. Their reading tiles and
//! their sound tiles look and sound alike, so either one fits either word.

use ts_kit::prelude::*;

pub const WORDS: usize = 4;
pub const PLACES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Characters,
    Reading,
    Sound,
    Meaning,
}

pub const KINDS: [Kind; 4] = [Kind::Characters, Kind::Reading, Kind::Sound, Kind::Meaning];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Characters => "characters",
            Kind::Reading => "reading",
            Kind::Sound => "sound",
            Kind::Meaning => "meaning",
        }
    }
    /// The tile could belong to another word that sounds the same.
    pub fn shared(self) -> bool {
        matches!(self, Kind::Reading | Kind::Sound)
    }
}

/// A word of the board. It is kept whole, because it can come from the dictionary.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub w: String,
    pub zy: String,
    pub py: String,
    pub en: String,
}

impl Card {
    pub fn new(w: &Word) -> Card {
        Card { id: w.id.clone(), w: w.w.clone(), zy: w.zy.clone(), py: w.py.clone(), en: w.en.clone() }
    }
    pub fn syl(&self) -> Vec<Syl> {
        ts_kit::lang::syllable::parse_zhuyin(&self.zy).unwrap_or_default()
    }
    pub fn reading(&self, r: Ruby) -> &str {
        if r == Ruby::Pinyin { &self.py } else { &self.zy }
    }
}

/// One tile: a word and what the tile shows of it. Its number is `word * 4 + kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub word: usize,
    pub kind: Kind,
}

impl Tile {
    pub fn of(n: usize) -> Tile {
        Tile { word: n / 4, kind: KINDS[n % 4] }
    }
}

/// Tiles that lie in one place. It keeps the number of the tile that lay there first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    pub id: usize,
    pub at: usize,
    pub tiles: Vec<usize>,
}

impl Stack {
    pub fn kinds(&self) -> Vec<Kind> {
        let mut k: Vec<Kind> = self.tiles.iter().map(|t| Tile::of(*t).kind).collect();
        k.sort();
        k
    }
    pub fn has(&self, k: Kind) -> bool {
        self.tiles.iter().any(|t| Tile::of(*t).kind == k)
    }
    pub fn done(&self) -> bool {
        self.tiles.len() == KINDS.len()
    }
    /// The word, once a tile says which one it is.
    pub fn fixed(&self) -> Option<usize> {
        self.tiles.iter().map(|t| Tile::of(*t)).find(|t| !t.kind.shared()).map(|t| t.word)
    }
    /// The word, or one that sounds like it.
    pub fn word(&self) -> usize {
        self.fixed().unwrap_or_else(|| Tile::of(self.tiles[0]).word)
    }
    pub fn missing(&self) -> Vec<Kind> {
        KINDS.into_iter().filter(|k| !self.has(*k)).collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub cards: Vec<Card>,
    pub stacks: Vec<Stack>,
}

impl Board {
    pub fn new(cards: Vec<Card>, rng: &mut Rng) -> Board {
        let mut places: Vec<usize> = (0..cards.len() * 4).collect();
        rng.shuffle(&mut places);
        let stacks = places.into_iter().enumerate().map(|(id, at)| Stack { id, at, tiles: vec![id] }).collect();
        Board { cards, stacks }
    }
    /// Saved data that does not describe a whole board is not used.
    pub fn is_whole(&self) -> bool {
        let mut t: Vec<usize> = self.stacks.iter().flat_map(|s| s.tiles.clone()).collect();
        t.sort_unstable();
        self.cards.len() == WORDS && t == (0..PLACES).collect::<Vec<_>>() && self.stacks.iter().all(|s| s.at < PLACES)
    }
    pub fn get(&self, id: usize) -> Option<&Stack> {
        self.stacks.iter().find(|s| s.id == id)
    }
    pub fn cleared(&self) -> bool {
        !self.stacks.is_empty() && self.stacks.iter().all(Stack::done)
    }
    /// Words that cannot be told apart by ear.
    pub fn same_sound(&self, a: usize, b: usize) -> bool {
        self.cards[a].zy == self.cards[b].zy
    }
    /// Pressing one after the other is a change of mind, not an answer, because one of them
    /// shows nothing that the other does not show too.
    pub fn same_kind(&self, a: &Stack, b: &Stack) -> bool {
        let within = |x: &Stack, y: &Stack| x.kinds().iter().all(|k| y.has(*k));
        within(a, b) || within(b, a)
    }
    pub fn fits(&self, a: &Stack, b: &Stack) -> bool {
        match (a.fixed(), b.fixed()) {
            (Some(x), Some(y)) => x == y,
            _ => self.same_sound(a.word(), b.word()),
        }
    }
    /// Puts `a` on `b`. When both hold a reading or a sound, which two words that sound alike
    /// make possible, the one of `a` stays where it was.
    pub fn join(&mut self, a: usize, b: usize) {
        let Some(i) = self.stacks.iter().position(|s| s.id == a) else { return };
        let from = self.stacks.remove(i);
        let Some(to) = self.stacks.iter_mut().find(|s| s.id == b) else { return };
        let (stay, go): (Vec<usize>, Vec<usize>) = from.tiles.iter().partition(|t| to.has(Tile::of(**t).kind));
        to.tiles.extend(go);
        if !stay.is_empty() {
            self.stacks.push(Stack { id: stay[0], at: from.at, tiles: stay });
        }
    }
    /// The nearest stack from `at` in a direction, for the arrow keys.
    pub fn toward(&self, at: usize, dx: i32, dy: i32) -> Option<usize> {
        let spot = |n: usize| ((n % 4) as i32, (n / 4) as i32);
        let (x, y) = spot(at);
        self.stacks
            .iter()
            .filter_map(|s| {
                let (sx, sy) = spot(s.at);
                let (ahead, aside) = ((sx - x) * dx + (sy - y) * dy, ((sx - x) * dy).abs() + ((sy - y) * dx).abs());
                (ahead > 0).then_some((ahead + 3 * aside, s.id))
            })
            .min()
            .map(|(_, id)| id)
    }
}

/// Both may lie on one board: no tile of one could pass for a tile of the other, except the
/// reading and the sound of words that have the same reading.
pub fn together(env: &Env, a: &Word, b: &Word) -> bool {
    a.w != b.w && !pick::same_meaning(&a.en, &b.en) && (a.zy == b.zy || env.clip_word(a).syl != env.clip_word(b).syl)
}

/// Words of the list that have the same syllables, whatever their tones.
pub fn sound_alikes(env: &Env) -> Vec<Vec<&Word>> {
    let mut by: BTreeMap<Vec<&str>, Vec<&Word>> = BTreeMap::new();
    for w in &env.words {
        let set = by.entry(w.syl.iter().map(|s| s.base.as_str()).collect()).or_default();
        if set.iter().all(|o| together(env, o, w)) {
            set.push(w);
        }
    }
    by.into_values().filter(|v| v.len() > 1).collect()
}

/// Four words. Two or three of them sound alike when the list has such words.
pub fn choose<M: 'static>(cx: &mut Cx<M>) -> Vec<Card> {
    let env = cx.env.clone();
    let past = pick::record(&cx.store, env.meta.slug);
    // Words that went badly come first, then new ones, then the ones that went well.
    let rank = |w: &Word| match past.get(&w.w) {
        Some(s) if *s < 0 => *s,
        None => 0,
        Some(s) => 1 + s,
    };
    let mut sets: Vec<(i32, u8, u64, Vec<&Word>)> = sound_alikes(&env)
        .into_iter()
        .map(|v| {
            let (bad, level) = (v.iter().map(|w| rank(w)).min(), v.iter().map(|w| w.level).max());
            (bad.unwrap_or(0), level.unwrap_or(1), cx.rng.next_u64(), v)
        })
        .collect();
    sets.sort_by_key(|s| (s.0, s.1, s.2));
    let mut out: Vec<Word> = Vec::new();
    if let Some((_, _, _, set)) = sets.into_iter().next() {
        let mut set: Vec<(i32, u64, &Word)> = set.into_iter().map(|w| (rank(w), cx.rng.next_u64(), w)).collect();
        set.sort_by_key(|s| (s.0, s.1));
        out.extend(set.into_iter().take(WORDS - 1).map(|s| s.2.clone()));
    }
    let mut add = |from: Vec<Word>| {
        for w in from {
            if out.len() < WORDS && out.iter().all(|o| together(&env, o, &w)) {
                out.push(w);
            }
        }
    };
    add(pick::words(cx, 12, |_| true));
    // A list that is too short or has too many words of one meaning is filled up.
    add(env.words.clone());
    if let Some(w) = env.words.first() {
        add(pick::others(&mut cx.rng, &env, w, 24));
    }
    out.iter().map(Card::new).collect()
}
