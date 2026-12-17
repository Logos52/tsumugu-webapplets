//! The words of a round: their tones in the dictionary and in speech, and who says them.

use ts_kit::lang::sandhi::{self, Rule};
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
    pub audio: Vec<AudioRef>,
}

impl Entry {
    /// A word of two syllables that somebody has recorded.
    fn new(w: &Word) -> Option<Entry> {
        let fits = w.syl.len() == 2 && w.w.chars().count() == 2 && w.syl[0].tone < 5;
        if !fits || w.audio.is_empty() {
            return None;
        }
        let said = sandhi::apply(&[(w.w.clone(), w.syl.clone())]);
        let [a, b] = said.as_slice() else { return None };
        Some(Entry {
            id: w.id.clone(),
            w: w.w.clone(),
            syl: w.syl.clone(),
            en: w.en.clone(),
            citation: [a.citation, b.citation],
            spoken: [a.spoken, b.spoken],
            rule: a.rule.or(b.rule),
            audio: w.audio.clone(),
        })
    }
}

/// One question.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    pub w: String,
    /// The person who was recorded.
    pub speaker: String,
    pub url: String,
}

/// Every word that can be asked.
pub struct Words {
    pub all: Vec<Entry>,
}

impl Words {
    pub fn new(env: &Env) -> Words {
        Words { all: env.words.iter().filter_map(Entry::new).collect() }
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
            let mut of: Vec<&AudioRef> = e.audio.iter().filter(|a| a.speaker != last).collect();
            if of.is_empty() {
                of = e.audio.iter().collect();
            }
            if let Some(a) = rng.pick(&of) {
                out.push(Trial { w: e.w.clone(), speaker: a.speaker.clone(), url: a.url.clone() });
            }
        }
        out
    }

    /// True when a saved trial can still be played.
    pub fn has(&self, t: &Trial) -> bool {
        self.get(&t.w).is_some_and(|e| e.audio.iter().any(|a| a.url == t.url))
    }
}
