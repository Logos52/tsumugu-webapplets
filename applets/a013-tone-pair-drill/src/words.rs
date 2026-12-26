use ts_kit::lang::sandhi;
use ts_kit::prelude::*;

pub const ROUND: usize = 10;
const BACK: usize = 4;
const CLEAR: &str = include_str!("clear.txt");

pub type Pair = [u8; 2];

pub fn is_clear(w: &str, voice: &str) -> bool {
    CLEAR.lines().filter_map(|l| l.split_once(' ')).any(|(v, words)| v == voice && words.split(' ').any(|x| x == w))
}

pub fn pair_of(w: &Word) -> Option<Pair> {
    let [a, b] = w.syl.as_slice() else { return None };
    let spoken = sandhi::apply(&[(w.w.clone(), w.syl.clone())]);
    let stays = spoken.iter().all(|s| s.spoken == s.citation);
    (stays && (1..=4).contains(&a.tone)).then_some([a.tone, b.tone])
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trial {
    pub id: String,
    pub w: String,
    pub en: String,
    pub syl: Vec<Syl>,
    pub pair: Pair,
    pub voice: String,
    pub url: String,
}

impl Trial {
    pub fn clip(&self) -> Clip {
        Clip { text: self.w.clone(), url: self.url.clone() }
    }
    pub fn can_play(&self, env: &Env) -> bool {
        let clip = Some(self.clip());
        env.word(&self.w).is_some_and(|w| (0..w.audio.len()).any(|n| env.say(Voice::for_tones(n), w) == clip))
    }
}

pub fn pool(env: &Env) -> Vec<Trial> {
    let of = |w: &Word| -> Vec<Trial> {
        let Some(pair) = pair_of(w) else { return vec![] };
        let fits = |a: &&AudioRef| Voice::for_tones(0).fits(a) && is_clear(&w.w, &a.speaker);
        let trial = |a: &AudioRef| Trial {
            id: w.id.clone(),
            w: w.w.clone(),
            en: w.en.clone(),
            syl: w.syl.clone(),
            pair,
            voice: a.speaker.clone(),
            url: a.url.clone(),
        };
        w.audio.iter().filter(fits).map(trial).collect()
    };
    env.words.iter().flat_map(of).collect()
}

pub fn round(from: &[&Trial], past: &BTreeMap<String, i32>, before: &[Trial], rng: &mut Rng) -> Vec<Trial> {
    let mut score: BTreeMap<Pair, i32> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for t in from {
        let of = score.entry(t.pair).or_default();
        if seen.insert(&t.w) {
            *of += past.get(&t.w).copied().unwrap_or(0);
        }
    }
    let mut pairs: Vec<(i32, u64, Pair)> = score.into_iter().map(|(p, s)| (s, rng.next_u64(), p)).collect();
    pairs.sort();
    let (weak, rest): (Vec<_>, Vec<_>) = pairs.into_iter().partition(|(s, _, _)| *s < 0);
    let (back, later) = weak.split_at(weak.len().min(BACK));
    let order: Vec<Pair> = back.iter().chain(&rest).chain(later).map(|(_, _, p)| *p).collect();
    let mut asked: Vec<Pair> = order.iter().copied().cycle().take(if order.is_empty() { 0 } else { ROUND }).collect();
    rng.shuffle(&mut asked);

    let mut out: Vec<Trial> = Vec::new();
    while !asked.is_empty() {
        let last = out.last().or(before.last()).map(|t| t.voice.clone());
        let other = |p: &Pair| from.iter().any(|t| t.pair == *p && Some(&t.voice) != last.as_ref());
        let pair = asked.remove(asked.iter().position(other).unwrap_or(0));
        let can = from.iter().filter(|t| t.pair == pair && out.iter().all(|o| o.id != t.id));
        let best = can.min_by_key(|t| {
            (
                Some(&t.voice) == last.as_ref(),
                before.iter().any(|o| o.id == t.id),
                past.get(&t.w).copied().unwrap_or(0),
                out.iter().filter(|o| o.voice == t.voice).count(),
                rng.next_u64(),
            )
        });
        out.extend(best.map(|t| (*t).clone()));
    }
    out
}
