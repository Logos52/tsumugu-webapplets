//! The recordings and the questions of a round.

use std::collections::BTreeSet;
use ts_kit::lang::sandhi;
use ts_kit::prelude::*;

/// With fewer speakers a learner gets used to the voice instead of the tone.
pub const SPEAKERS: usize = 3;
/// Words of one syllable in a round, two for each full tone.
const ALONE: [u8; 8] = [1, 2, 3, 4, 1, 2, 3, 4];

/// One recording to listen to. The question is always about the last syllable.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    /// Id of the word in the list.
    pub id: String,
    pub w: String,
    pub en: String,
    pub syl: Vec<String>,
    /// The tones as spoken.
    pub tones: Vec<u8>,
    pub speaker: String,
    pub url: String,
}

impl Trial {
    /// The right answer: 1 to 4, or 5 for neutral.
    pub fn tone(&self) -> u8 {
        self.tones.last().copied().unwrap_or(5)
    }
    pub fn is_word(&self) -> bool {
        self.syl.len() > 1
    }
    pub fn syls(&self) -> Vec<Syl> {
        self.syl.iter().zip(&self.tones).filter_map(|(s, t)| Syl::new(s, *t)).collect()
    }
    /// The tones with another one on the last syllable.
    pub fn tones_with(&self, last: u8) -> Vec<u8> {
        let mut t = self.tones.clone();
        if let Some(x) = t.last_mut() {
            *x = last;
        }
        t
    }
}

/// Every recording of a word with one or two syllables.
pub struct Voices {
    pub pool: Vec<Trial>,
}

impl Voices {
    pub fn new(env: &Env) -> Result<Voices, Fault> {
        let mut pool = Vec::new();
        for w in env.words.iter().filter(|w| (1..=2).contains(&w.syl.len())) {
            let tones: Vec<u8> = sandhi::apply(&[(w.w.clone(), w.syl.clone())]).iter().map(|s| s.spoken).collect();
            pool.extend(w.audio.iter().map(|a| Trial {
                id: w.id.clone(),
                w: w.w.clone(),
                en: w.en.clone(),
                syl: w.syl.iter().map(|s| s.base.clone()).collect(),
                tones: tones.clone(),
                speaker: a.speaker.clone(),
                url: a.url.clone(),
            }));
        }
        let n = pool.iter().map(|t| t.speaker.as_str()).collect::<BTreeSet<_>>().len();
        // Without any recording the first screen says so.
        if (1..SPEAKERS).contains(&n) {
            let what = format!(
                "There are not enough voices. This drill needs recordings by at least {SPEAKERS} different people, and this word list has {n}."
            );
            return Err(Fault::new(ErrorCode::MissingPack, what));
        }
        Ok(Voices { pool })
    }

    /// Trials for one round: first words of one syllable, then words of two. `weak` holds
    /// the tones from worst to best known; the first two come once more. No two neighbours
    /// have the same speaker, and `before` is the one who spoke last.
    pub fn round(&self, rng: &mut Rng, weak: &[u8], before: &str) -> Vec<Trial> {
        let mut alone = ALONE.to_vec();
        rng.shuffle(&mut alone);
        let mut words = vec![5, 5];
        words.extend(weak.iter().filter(|t| **t < 5).take(2));
        rng.shuffle(&mut words);
        let plan = alone.into_iter().map(|t| (false, t)).chain(words.into_iter().map(|t| (true, t)));

        let mut out: Vec<Trial> = Vec::new();
        for (word, tone) in plan {
            let last = out.last().map_or(before, |t| t.speaker.as_str());
            let new = |t: &Trial| out.iter().all(|o| o.syl != t.syl);
            // A small pack may not have what was planned. The change of speaker is never given up.
            let wishes: [&dyn Fn(&Trial) -> bool; 5] = [
                &|t| t.tone() == tone && t.is_word() == word && new(t),
                &|t| t.tone() == tone && new(t),
                &|t| t.tone() == tone,
                &new,
                &|_| true,
            ];
            let Some(fit) = wishes.iter().find_map(|fits| {
                let v: Vec<&Trial> = self.pool.iter().filter(|t| t.speaker != last && fits(t)).collect();
                (!v.is_empty()).then_some(v)
            }) else {
                continue;
            };
            let spoke = |s: &str| out.iter().filter(|t| t.speaker == s).count();
            let least = fit.iter().map(|t| spoke(&t.speaker)).min().unwrap_or(0);
            let fit: Vec<&Trial> = fit.into_iter().filter(|t| spoke(&t.speaker) == least).collect();
            out.push(fit[rng.below(fit.len())].clone());
        }
        out
    }
}

/// The full tones and the neutral one, worst known first, from the last answers for each.
pub fn weakest(store: &Store, applet: &str, rng: &mut Rng) -> Vec<u8> {
    let mut all: Vec<(i32, u64, u8)> = (1..=5u8)
        .map(|t| {
            let log = store.log();
            let mine = log.iter().rev().filter(|r| r.applet == applet);
            let of = mine.filter(|r| r.detail.as_ref().and_then(|d| d.get("expected")).and_then(Value::as_u64) == Some(t.into()));
            let score = of.take(10).map(|r| if r.correct == Some(true) { 1 } else { -2 }).sum();
            (score, rng.next_u64(), t)
        })
        .collect();
    all.sort_unstable();
    all.into_iter().map(|(_, _, t)| t).collect()
}
