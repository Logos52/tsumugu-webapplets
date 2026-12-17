//! A square of characters with words in it, from left to right or from top to bottom.

use ts_kit::lang::lexicon::Lexicon;
use ts_kit::prelude::*;

/// Squares on one side. Six of them are still wide enough to press on the narrowest phone.
pub const SIDE: usize = 6;
pub const SQUARES: usize = SIDE * SIDE;

/// A word of a round. It is kept whole, because it can come from the dictionary.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub w: String,
    pub zy: String,
    pub en: String,
}

impl Card {
    pub fn new(w: &Word) -> Card {
        Card { id: w.id.clone(), w: w.w.clone(), zy: w.zy.clone(), en: w.en.clone() }
    }
    pub fn syl(&self) -> Vec<Syl> {
        ts_kit::lang::syllable::parse_zhuyin(&self.zy).unwrap_or_default()
    }
    pub fn len(&self) -> usize {
        self.w.chars().count()
    }
    pub fn is_empty(&self) -> bool {
        self.w.is_empty()
    }
}

/// A word and where it lies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    pub card: Card,
    pub at: usize,
    pub down: bool,
    pub found: bool,
    /// The learner was shown where it begins.
    pub hinted: bool,
}

impl Placed {
    pub fn squares(&self) -> Vec<usize> {
        run(self.at, self.down, self.card.len())
    }
    pub fn end(&self) -> usize {
        self.squares().last().copied().unwrap_or(self.at)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    /// The characters row by row, as one string.
    pub text: String,
    pub words: Vec<Placed>,
}

fn run(at: usize, down: bool, n: usize) -> Vec<usize> {
    (0..n).map(|k| at + k * if down { SIDE } else { 1 }).collect()
}

/// Every stretch of 2 to `SIDE` squares that can be read as a word, as squares.
fn stretches() -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    for at in 0..SQUARES {
        for down in [false, true] {
            let room = SIDE - if down { at / SIDE } else { at % SIDE };
            out.extend((2..=room).map(|n| run(at, down, n)));
        }
    }
    out
}

impl Grid {
    pub fn chars(&self) -> Vec<char> {
        self.text.chars().collect()
    }
    /// Saved data is used only when every word is where it says it is.
    pub fn is_whole(&self) -> bool {
        let c = self.chars();
        c.len() == SQUARES
            && !self.words.is_empty()
            && self.words.iter().all(|p| {
                let room = SIDE - if p.down { p.at / SIDE } else { p.at % SIDE };
                p.at < SQUARES && p.card.len() <= room && p.squares().iter().map(|i| c[*i]).collect::<String>() == p.card.w
            })
    }

    /// Puts the words into the square and fills the rest with characters of `other`, so that
    /// no word of the dictionary can be read except the ones that are asked for.
    pub fn build(cards: &[Card], other: &[char], lex: &Lexicon, rng: &mut Rng) -> Option<Grid> {
        (0..60).find_map(|_| Grid::attempt(cards, other, lex, rng))
    }

    fn attempt(cards: &[Card], other: &[char], lex: &Lexicon, rng: &mut Rng) -> Option<Grid> {
        let mut cells: Vec<Option<char>> = vec![None; SQUARES];
        let mut order: Vec<usize> = (0..cards.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(cards[*i].len()));
        let mut words: Vec<(usize, Placed)> = Vec::new();
        for (k, i) in order.into_iter().enumerate() {
            let (card, chars) = (&cards[i], cards[i].w.chars().collect::<Vec<_>>());
            // Every other word goes down, so both directions come up.
            let down = k % 2 == 1;
            let spot = (0..80).find_map(|_| {
                let (a, b) = (rng.below(SIDE + 1 - chars.len()), rng.below(SIDE));
                let at = if down { a * SIDE + b } else { b * SIDE + a };
                run(at, down, chars.len()).iter().zip(&chars).all(|(s, c)| cells[*s].is_none_or(|x| x == *c)).then_some(at)
            })?;
            for (s, c) in run(spot, down, chars.len()).into_iter().zip(chars) {
                cells[s] = Some(c);
            }
            words.push((i, Placed { card: card.clone(), at: spot, down, found: false, hinted: false }));
        }
        words.sort_by_key(|(i, _)| *i);
        let words: Vec<Placed> = words.into_iter().map(|(_, p)| p).collect();
        let asked: Vec<Vec<usize>> = words.iter().map(Placed::squares).collect();
        let all = stretches();
        let clean = |cells: &[Option<char>], at: Option<usize>| {
            all.iter().filter(|s| at.is_none_or(|a| s.contains(&a)) && !asked.contains(s)).all(|s| {
                let w: Option<String> = s.iter().map(|i| cells[*i]).collect();
                w.is_none_or(|w| !lex.contains(&w))
            })
        };
        if !clean(&cells, None) {
            return None;
        }
        for i in 0..SQUARES {
            if cells[i].is_some() {
                continue;
            }
            let fits = (0..30).any(|_| {
                cells[i] = rng.pick(other).copied();
                cells[i].is_some() && clean(&cells, Some(i))
            });
            if !fits {
                return None;
            }
        }
        Some(Grid { text: cells.into_iter().flatten().collect(), words })
    }

    /// The word that lies exactly between two squares, whichever end comes first.
    pub fn between(&self, a: usize, b: usize) -> Option<usize> {
        self.words.iter().position(|p| (p.at, p.end()) == (a, b) || (p.at, p.end()) == (b, a))
    }
}

/// The square nearest to `to` that lies in the same row or column as `from`.
pub fn snap(from: usize, to: usize) -> usize {
    let (x, y, tx, ty) = (from % SIDE, from / SIDE, to % SIDE, to / SIDE);
    if tx.abs_diff(x) >= ty.abs_diff(y) { y * SIDE + tx } else { ty * SIDE + x }
}

/// The squares from one to another in a row or a column.
pub fn path(a: usize, b: usize) -> Vec<usize> {
    let (a, b) = (a.min(b), a.max(b));
    if a / SIDE == b / SIDE { (a..=b).collect() } else { (a..=b).step_by(SIDE).collect() }
}
