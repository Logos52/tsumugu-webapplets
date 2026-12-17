//! The words of a round: their tones in the dictionary and in speech, and who says them.

use ts_kit::audio::synth;
use ts_kit::lang::sandhi::{self, Rule};
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::packs::{self, AudioPack, SoundPack};
use ts_kit::prelude::*;

/// Words of two syllables in a round, with one word of each kind of tone change among them.
pub const ROUND: usize = 10;
/// Most pairs in a round that come back because they went badly.
const BACK: usize = 4;

pub type Pair = [u8; 2];

/// "2-3". The neutral tone is 5.
pub fn label(p: Pair) -> String {
    format!("{}-{}", p[0], p[1])
}

/// A word that can be asked.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub w: String,
    pub syl: Vec<Syl>,
    pub en: String,
    /// The tones in the dictionary.
    pub citation: Pair,
    /// The tones as spoken. This is the right answer.
    pub spoken: Pair,
    /// Why the two differ.
    pub rule: Option<Rule>,
    /// Recordings: who speaks, and the address.
    pub recorded: Vec<(String, String)>,
}

impl Entry {
    fn new(id: &str, w: &str, syl: Vec<Syl>, en: &str) -> Option<Entry> {
        let fits = syl.len() == 2 && w.chars().count() == 2 && syl[0].tone < 5 && syl.iter().all(|s| synth::known(&s.base));
        if !fits || en.is_empty() {
            return None;
        }
        let said = sandhi::apply(&[(w.to_string(), syl.clone())]);
        let [a, b] = said.as_slice() else { return None };
        Some(Entry {
            id: id.into(),
            w: w.into(),
            en: en.into(),
            citation: [a.citation, b.citation],
            spoken: [a.spoken, b.spoken],
            rule: a.rule.or(b.rule),
            recorded: vec![],
            syl,
        })
    }
}

/// One question.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    pub w: String,
    /// A computer voice of the sound pack, or the name of a person who was recorded. Empty for
    /// the device's own voice.
    pub speaker: String,
    pub url: Option<String>,
}

pub struct Words {
    pub all: Vec<Entry>,
    /// The computer voices of the sound pack.
    pub voices: Vec<packs::Speaker>,
}

pub fn computer_voice(speaker: &str) -> Option<u8> {
    synth::voices().iter().position(|v| v.id == speaker).map(|i| i as u8)
}

impl Words {
    /// The words of `sounds.json`, of the sound pack and of the learner's list.
    pub fn new(env: &Env) -> Result<Words, Fault> {
        let audio: AudioPack = env.pack("tones")?;
        let sounds: SoundPack = env.pack("sounds")?;
        let mut all: Vec<Entry> = Vec::new();
        let mut add = |e: Option<Entry>| {
            if let Some(e) = e.filter(|e| all.iter().all(|x| x.w != e.w)) {
                all.push(e);
            }
        };
        let id = |w: &str| env.word(w).map_or(w.to_string(), |x| x.id.clone());
        for p in &sounds.pairs {
            add(parse_zhuyin(&p.zy).and_then(|s| Entry::new(&id(&p.w), &p.w, s, &p.en)));
        }
        for c in audio.clips.iter().filter(|c| c.syl.len() == 2) {
            let e = env.lex.get(&c.w);
            add(e.and_then(|e| Entry::new(&id(&c.w), &c.w, parse_zhuyin(&e.zy)?, &e.en)));
        }
        for w in &env.words {
            add(Entry::new(&w.id, &w.w, w.syl.clone(), &w.en));
        }
        if all.is_empty() {
            return Err(Fault::pack("sounds", "it has no words of two syllables"));
        }
        let name = |id: &str| audio.speakers.iter().find(|s| s.id == id).map_or(id, |s| s.label.as_str()).to_string();
        for e in &mut all {
            // A recording with other tones would not match the answer, so it is left out.
            let clips = audio.clips.iter().filter(|c| c.w == e.w && c.tones == e.spoken);
            e.recorded = clips.filter_map(|c| Some((name(&c.speaker), c.url.clone()?))).collect();
            let own = env.word(&e.w).map_or(&[][..], |w| &w.audio);
            e.recorded.extend(own.iter().map(|a| (a.speaker.clone(), a.url.clone())));
        }
        let voices = audio.speakers.into_iter().filter(|s| computer_voice(&s.id).is_some()).collect();
        Ok(Words { all, voices })
    }

    pub fn get(&self, w: &str) -> Option<&Entry> {
        self.all.iter().find(|e| e.w == w)
    }

    /// Words for one round: each has another pair of tones, and two of them change a tone in
    /// speech. Up to four pairs that went badly come back, then new ones follow.
    pub fn round(&self, rng: &mut Rng, past: &BTreeMap<String, i32>) -> Vec<Trial> {
        let rank = |e: &Entry| match past.get(&e.w) {
            Some(s) if *s < 0 => *s,
            None => 0,
            Some(s) => 1 + *s,
        };
        let mut mixed: Vec<&Entry> = self.all.iter().collect();
        rng.shuffle(&mut mixed);
        // 你好 is the best known example, so it comes before the other new words.
        let best = |of: &dyn Fn(&Entry) -> bool| mixed.iter().copied().filter(|e| of(e)).min_by_key(|e| (rank(e), e.w != "你好"));
        let third = best(&|e| e.rule == Some(Rule::ThirdThird));
        let yi_bu = best(&|e| matches!(e.rule, Some(Rule::Yi | Rule::Bu)));

        let mut pairs: BTreeMap<Pair, Vec<&Entry>> = BTreeMap::new();
        for e in mixed.iter().copied().filter(|e| e.rule.is_none()) {
            pairs.entry(e.spoken).or_default().push(e);
        }
        let mut pairs: Vec<(i32, u64, &Entry)> = pairs
            .into_values()
            .filter_map(|v| {
                let bad: i32 = v.iter().map(|e| rank(e).min(0)).sum();
                let asked = v.iter().filter(|e| past.contains_key(&e.w)).count() as i32;
                Some((if bad < 0 { bad } else { asked }, rng.next_u64(), v.into_iter().min_by_key(|e| rank(e))?))
            })
            .collect();
        pairs.sort_by_key(|(a, b, _)| (*a, *b));
        let changed: Vec<&Entry> = [third, yi_bu].into_iter().flatten().collect();
        // The worst pairs come back, but they do not fill the round: the other pairs have to come
        // up too. Without enough of those, the rest of the weak ones follow.
        let (weak, rest): (Vec<_>, Vec<_>) = pairs.into_iter().partition(|(r, _, _)| *r < 0);
        let (back, later) = weak.split_at(weak.len().min(BACK));
        let order = back.iter().chain(&rest).chain(later);
        let mut words: Vec<&Entry> = order.take(ROUND - changed.len()).map(|(_, _, e)| *e).collect();
        rng.shuffle(&mut words);
        // The words that change a tone come in the second half.
        for e in changed {
            let half = words.len() / 2;
            let at = half + rng.below(words.len() - half + 1);
            words.insert(at, e);
        }

        let mut out: Vec<Trial> = Vec::new();
        for e in words {
            let last = out.last().map_or("", |t| t.speaker.as_str());
            let people: Vec<Trial> =
                e.recorded.iter().map(|(who, url)| Trial { w: e.w.clone(), speaker: who.clone(), url: Some(url.clone()) }).collect();
            let voices = self.voices.iter().map(|s| Trial { w: e.w.clone(), speaker: s.id.clone(), url: None }).collect();
            let of: Vec<Trial> = if people.is_empty() { voices } else { people };
            let other: Vec<Trial> = of.iter().filter(|t| t.speaker != last).cloned().collect();
            let t = rng.pick(if other.is_empty() { &of } else { &other }).cloned();
            out.push(t.unwrap_or_else(|| Trial { w: e.w.clone(), ..Trial::default() }));
        }
        out
    }

    /// True when a saved trial can still be played.
    pub fn has(&self, t: &Trial) -> bool {
        self.get(&t.w).is_some_and(|e| match &t.url {
            Some(u) => e.recorded.iter().any(|(_, x)| x == u),
            None => t.speaker.is_empty() || self.voices.iter().any(|v| v.id == t.speaker),
        })
    }
}
