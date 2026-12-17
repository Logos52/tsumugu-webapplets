//! The pairs of words and what tells the two words apart.

use ts_kit::lang::sandhi;
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::packs::{LexEntry, MinimalPair, SoundPack};
use ts_kit::prelude::*;

/// Pairs of each kind in a round.
const EACH: usize = 2;
const ROUND: usize = 12;

/// One word of a pair.
#[derive(Clone, Debug)]
pub struct Side {
    pub w: String,
    pub en: String,
    pub syl: Vec<Syl>,
    /// Tones as spoken.
    pub spoken: Vec<u8>,
}

impl Side {
    fn new(e: &LexEntry) -> Option<Side> {
        let syl = parse_zhuyin(&e.zy).filter(|s| !s.is_empty())?;
        let spoken = sandhi::apply(&[(e.w.clone(), syl.clone())]).iter().map(|s| s.spoken).collect();
        Some(Side { w: e.w.clone(), en: e.en.clone(), syl, spoken })
    }
    /// The word is always said alone. A recording from the learner's list is used when there is one.
    pub fn clip(&self, env: &Env) -> Clip {
        let url = env.word(&self.w).and_then(|w| w.audio.first()).map(|a| a.url.clone());
        Clip { text: self.w.clone(), syl: self.syl.iter().map(|s| s.base.clone()).zip(self.spoken.iter().copied()).collect(), url }
    }
}

#[derive(Clone, Debug)]
pub struct Pair {
    pub id: String,
    pub contrast: String,
    /// What to know about this pair, from the pack.
    pub note: Option<String>,
    pub of: [Side; 2],
}

impl Pair {
    /// `None` when the words differ in more than tones and initials. Pairs that differ in the
    /// end of the syllable are another exercise.
    fn new(p: &MinimalPair) -> Option<Pair> {
        let of = [Side::new(&p.a)?, Side::new(&p.b)?];
        let pair = Pair { id: p.id.clone(), contrast: p.contrast.clone(), note: p.note.clone(), of };
        let [a, b] = &pair.of;
        let finals = a.syl.len() == b.syl.len() && a.syl.iter().zip(&b.syl).all(|(x, y)| x.final_() == y.final_());
        let fits = finals && if pair.is_tone() { pair.same_initials() && a.syl != b.syl } else { !pair.same_initials() };
        fits.then_some(pair)
    }
    pub fn is_tone(&self) -> bool {
        self.contrast == "tone"
    }
    pub fn same_initials(&self) -> bool {
        let [a, b] = &self.of;
        a.syl.iter().zip(&b.syl).all(|(x, y)| x.initial() == y.initial())
    }
    pub fn same_tones(&self) -> bool {
        let [a, b] = &self.of;
        a.syl.iter().zip(&b.syl).all(|(x, y)| x.tone == y.tone)
    }
    /// What sets one of the two words apart: "tone 3", "tones 2-3", "starts with ㄓ (zh)".
    pub fn sign(&self, side: usize, ruby: Ruby) -> String {
        let s = &self.of[side];
        let tones = match s.spoken.as_slice() {
            [5] => "neutral tone".to_string(),
            [t] => format!("tone {t}"),
            many => format!("tones {}", many.iter().map(u8::to_string).collect::<Vec<_>>().join("-")),
        };
        if self.is_tone() {
            return tones;
        }
        let other = &self.of[1 - side];
        let start = s.syl.iter().zip(&other.syl).find(|(x, y)| x.initial() != y.initial()).map_or(String::new(), |(x, _)| {
            // The letter in the script that the learner reads, with the pinyin that names the contrast.
            let letter = x.zhuyin_parts().0.chars().next().filter(|_| ruby != Ruby::Pinyin);
            letter.map_or_else(|| x.initial().to_string(), |z| format!("{z} ({})", x.initial()))
        });
        if self.same_tones() { format!("starts with {start}") } else { format!("starts with {start}, {tones}") }
    }
}

/// The name of a kind of contrast: "Tone", "zh and z".
pub fn kind(contrast: &str) -> String {
    if contrast == "tone" { "Tone".into() } else { contrast.replace(" / ", " and ") }
}

/// The pairs of the pack that differ only in tones or initials.
pub fn load(env: &Env) -> Result<Vec<Pair>, Fault> {
    let pack: SoundPack = env.pack("sounds")?;
    let all: Vec<Pair> = pack.minimal.iter().filter_map(Pair::new).collect();
    if all.is_empty() { Err(Fault::pack("sounds", "it has no pairs of words to compare")) } else { Ok(all) }
}

/// One question.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    /// Id of the pair.
    pub pair: String,
    /// Which word of the pair is on the left, 0 or 1.
    pub left: usize,
    /// Where the word that is played stands: 0 is left, 1 is right.
    pub answer: usize,
}

/// A round with every kind of contrast: first tones, then the sounds that are kept apart
/// everywhere, then the ones that many speakers in Taiwan say alike. `past` holds how each
/// pair went. One pair of each kind that went badly comes back; the other one is new while
/// there are new ones.
pub fn round(all: &[Pair], past: &BTreeMap<String, i32>, rng: &mut Rng) -> Vec<Trial> {
    let rank = |p: &Pair| past.get(&p.id).map_or(0, |s| if *s < 0 { *s } else { 1 + *s });
    let mut all: Vec<&Pair> = all.iter().collect();
    rng.shuffle(&mut all);
    all.sort_by_key(|p| rank(p));
    let mut steps: [Vec<&Pair>; 3] = Default::default();
    for p in all {
        let step = match p.note {
            _ if p.is_tone() => 0,
            None => 1,
            Some(_) => 2,
        };
        let mut kept = steps[step].iter().filter(|x| x.contrast == p.contrast);
        let full = kept.clone().count() == EACH;
        if !full && !(rank(p) < 0 && kept.any(|x| rank(x) < 0)) {
            steps[step].push(p);
        }
    }
    let mut out = Vec::new();
    for mut v in steps {
        rng.shuffle(&mut v);
        out.extend(v.into_iter().map(|p| Trial { pair: p.id.clone(), left: rng.below(2), answer: rng.below(2) }));
    }
    out.truncate(ROUND);
    out
}
