use ts_kit::packs::BookPack;
use ts_kit::prelude::*;

pub const PAIRS: usize = 5;
pub const BOARDS: usize = 3;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub left: Vec<usize>,
    pub right: Vec<usize>,
    pub voice: Voice,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Round {
    pub from: u8,
    pub words: Vec<Word>,
    pub boards: Vec<Board>,
}

impl Round {
    pub fn deal(rng: &mut Rng, book: &BookPack, from: u8, ranked: Vec<Word>) -> Round {
        let many = (ranked.len() / PAIRS).clamp(1, BOARDS);
        let mut boards: Vec<Vec<Word>> = vec![vec![]; many];
        for w in ranked {
            let fits = |b: &&mut Vec<Word>| b.len() < PAIRS && b.iter().all(|o| !book::too_near(book, o, &w));
            if let Some(b) = boards.iter_mut().find(fits) {
                b.push(w);
            }
        }
        boards.retain(|b| b.len() > 1);
        let voice = rng.below(Voice::COUNT);
        let mut round = Round { from, ..Round::default() };
        for (n, b) in boards.into_iter().enumerate() {
            let first = round.words.len();
            let mut left: Vec<usize> = (first..first + b.len()).collect();
            rng.shuffle(&mut left);
            let mut right = left.clone();
            rng.shuffle(&mut right);
            round.words.extend(b);
            round.boards.push(Board { left, right, voice: Voice::turn(voice + n) });
        }
        round
    }

    pub fn clips(&self, env: &Env) -> Vec<Clip> {
        self.boards.iter().flat_map(|b| b.left.iter().filter_map(|i| env.say(b.voice, self.words.get(*i)?))).collect()
    }
}
