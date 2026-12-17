//! The voices and the syllables of a round.

use std::collections::BTreeSet;
use ts_kit::audio::synth;
use ts_kit::packs::{self, AudioPack, SoundPack};
use ts_kit::prelude::*;

/// With fewer voices a learner gets used to the voice instead of the tone.
pub const VOICES: usize = 3;
/// Syllables said alone in a round, two for each full tone.
const ALONE: [u8; 8] = [1, 2, 3, 4, 1, 2, 3, 4];

/// One thing to listen to. The question is always about the last syllable.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    /// The syllables with their tones, such as "ma3" or "zhuo1zi5".
    pub id: String,
    /// The word in characters, or empty for a syllable alone.
    pub w: String,
    pub syl: Vec<String>,
    pub tones: Vec<u8>,
    /// Id of the speaker in the pack.
    pub speaker: String,
    /// The recording. Without one, the speaker is a computer voice.
    pub url: Option<String>,
}

impl Trial {
    fn new(w: &str, syl: Vec<String>, tones: Vec<u8>, speaker: &str, url: Option<String>) -> Trial {
        let id = syl.iter().zip(&tones).map(|(s, t)| format!("{s}{t}")).collect();
        Trial { id, w: w.into(), syl, tones, speaker: speaker.into(), url }
    }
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
    /// The same sound with another tone on the last syllable.
    pub fn tones_with(&self, last: u8) -> Vec<u8> {
        let mut t = self.tones.clone();
        if let Some(x) = t.last_mut() {
            *x = last;
        }
        t
    }
}

pub fn computer_voice(speaker: &str) -> Option<u8> {
    synth::voices().iter().position(|v| v.id == speaker).map(|i| i as u8)
}

/// Everything the packs can play.
pub struct Voices {
    pub speakers: Vec<packs::Speaker>,
    pub pool: Vec<Trial>,
}

impl Voices {
    pub fn new(env: &Env) -> Result<Voices, Fault> {
        let pack: AudioPack = env.pack("tones")?;
        let sounds: SoundPack = env.pack("sounds")?;
        let named = |id: &str| pack.speakers.iter().any(|s| s.id == id);
        let mut pool: Vec<Trial> = pack
            .clips
            .iter()
            .filter(|c| named(&c.speaker) && !c.syl.is_empty() && c.syl.len() == c.tones.len())
            .filter(|c| c.tones.iter().all(|t| (1..=5).contains(t)))
            .filter(|c| c.url.is_some() || computer_voice(&c.speaker).is_some() && c.syl.iter().all(|s| synth::known(s)))
            .map(|c| Trial::new(&c.w, c.syl.clone(), c.tones.clone(), &c.speaker, c.url.clone()))
            .collect();
        let heard: BTreeSet<&str> = pool.iter().map(|t| t.speaker.as_str()).collect();
        let speakers: Vec<packs::Speaker> = pack.speakers.iter().filter(|s| heard.contains(s.id.as_str())).cloned().collect();
        if heard.len() < VOICES {
            return Err(Fault::new(
                ErrorCode::MissingPack,
                format!(
                    "There are not enough voices. This drill needs at least {VOICES} different speakers, and its sound pack \"tones\" has {}.",
                    heard.len()
                ),
            ));
        }
        // Words with a full second tone. Without them, every word would end in a neutral tone
        // and nobody would have to listen.
        for s in speakers.iter().filter(|s| computer_voice(&s.id).is_some()) {
            for p in sounds.pairs.iter().filter(|p| p.citation == p.spoken && p.spoken.last().is_some_and(|t| *t < 5)) {
                let Some(syl) = ts_kit::lang::syllable::parse_zhuyin(&p.zy) else { continue };
                let syl: Vec<String> = syl.into_iter().map(|s| s.base).collect();
                if syl.iter().all(|s| synth::known(s)) {
                    pool.push(Trial::new(&p.w, syl, p.spoken.clone(), &s.id, None));
                }
            }
        }
        Ok(Voices { speakers, pool })
    }

    pub fn speaker(&self, id: &str) -> Option<&packs::Speaker> {
        self.speakers.iter().find(|s| s.id == id)
    }

    /// Trials for one round: first syllables alone, then words of two syllables. `weak` holds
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
