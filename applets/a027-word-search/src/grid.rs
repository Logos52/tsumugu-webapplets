use ts_kit::lang::script::is_han;
use ts_kit::prelude::*;

pub const SIDE: usize = 7;
pub const WORDS: usize = 6;
const TRIES: usize = 60;

pub type Places = Vec<Vec<usize>>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    pub cells: Vec<char>,
    pub places: Places,
}

pub fn fits(w: &Word) -> bool {
    (2..=4).contains(&w.w.chars().count()) && w.w.chars().all(is_han) && !w.en.is_empty()
}

pub fn line(a: usize, b: usize) -> Vec<usize> {
    let ((ar, ac), (br, bc)) = ((a / SIDE, a % SIDE), (b / SIDE, b % SIDE));
    let along = |from: usize, to: usize| -> Vec<usize> { if from <= to { (from..=to).collect() } else { (to..=from).rev().collect() } };
    if ac.abs_diff(bc) >= ar.abs_diff(br) {
        along(ac, bc).into_iter().map(|c| ar * SIDE + c).collect()
    } else {
        along(ar, br).into_iter().map(|r| r * SIDE + ac).collect()
    }
}

impl Grid {
    pub fn text(&self, of: &[usize]) -> String {
        of.iter().filter_map(|i| self.cells.get(*i)).collect()
    }

    pub fn is_whole(&self, words: &[Word]) -> bool {
        let there = |(p, w): (&Vec<usize>, &Word)| self.text(p) == w.w;
        self.cells.len() == SIDE * SIDE && self.places.len() == words.len() && self.places.iter().zip(words).all(there)
    }

    pub fn lay(rng: &mut Rng, words: &[Word], fill: &[char]) -> Option<Grid> {
        (0..TRIES).find_map(|_| Grid::attempt(rng, words)).map(|(cells, places)| {
            let own: BTreeSet<char> = words.iter().flat_map(|w| w.w.chars()).collect();
            let rest: Vec<char> = fill.iter().copied().filter(|c| !own.contains(c)).collect();
            let cells = cells.into_iter().map(|c| c.or_else(|| rng.pick(&rest).copied()).unwrap_or('一')).collect();
            Grid { cells, places }
        })
    }

    fn attempt(rng: &mut Rng, words: &[Word]) -> Option<(Vec<Option<char>>, Places)> {
        let mut cells = vec![None; SIDE * SIDE];
        let mut places = vec![vec![]; words.len()];
        let mut order: Vec<usize> = (0..words.len()).collect();
        order.sort_by_cached_key(|i| std::cmp::Reverse(words[*i].w.chars().count()));
        for (n, i) in order.into_iter().enumerate() {
            let w: Vec<char> = words[i].w.chars().collect();
            let mut all: Vec<Vec<usize>> = vec![];
            for k in 0..SIDE * SIDE {
                let (r, c) = (k / SIDE, k % SIDE);
                if c + w.len() <= SIDE {
                    all.push((0..w.len()).map(|d| k + d).collect());
                }
                if r + w.len() <= SIDE {
                    all.push((0..w.len()).map(|d| k + d * SIDE).collect());
                }
            }
            all.retain(|p| p.iter().zip(&w).all(|(k, c)| cells[*k].is_none_or(|x| x == *c)) && p.iter().any(|k| cells[*k].is_none()));
            let across = |p: &Vec<usize>| p[1] == p[0] + 1;
            let want = n % 2 == 0;
            let even: Vec<Vec<usize>> = all.iter().filter(|p| across(p) == want).cloned().collect();
            let place = rng.pick(if even.is_empty() { &all } else { &even })?.clone();
            for (k, c) in place.iter().zip(&w) {
                cells[*k] = Some(*c);
            }
            places[i] = place;
        }
        Some((cells, places))
    }
}
