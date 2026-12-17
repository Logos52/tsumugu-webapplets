//! The questions of a round and the order of its words.

use ts_kit::lang::sandhi;
use ts_kit::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The meaning is shown; pick the characters.
    #[default]
    Characters,
    /// The characters are shown; pick the meaning.
    Meaning,
    /// The characters and the meaning are shown; pick the reading by its tone.
    Tone,
}

/// One option. It is kept whole, because a wrong answer can come from the dictionary.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub w: String,
    /// Zhuyin, syllables separated by a space.
    pub zy: String,
    pub en: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub options: Vec<Choice>,
    pub answer: usize,
    pub chosen: Option<usize>,
}

impl Item {
    pub fn word(&self) -> Option<&Choice> {
        self.options.get(self.answer)
    }
    pub fn right(&self) -> bool {
        self.chosen == Some(self.answer)
    }
}

/// With tone questions, one question in three is about a tone.
pub fn kinds(early: bool) -> &'static [Kind] {
    if early { &[Kind::Characters, Kind::Meaning] } else { &[Kind::Characters, Kind::Meaning, Kind::Tone] }
}

pub fn ask(rng: &mut Rng, env: &Env, w: &Word, early: bool) -> Item {
    let kinds = kinds(early);
    let mut kind = kinds[rng.below(kinds.len())];
    let mut wrong = Vec::new();
    if kind == Kind::Tone {
        wrong = other_tones(rng, w);
        if wrong.is_empty() {
            kind = Kind::Meaning;
        }
    }
    if kind != Kind::Tone {
        wrong = pick::others(rng, env, w, 3).into_iter().map(|o| Choice { w: o.w, zy: o.zy, en: o.en }).collect();
    }
    let (options, answer) = pick::mix(rng, Choice { w: w.w.clone(), zy: w.zy.clone(), en: w.en.clone() }, wrong);
    Item { kind, options, answer, chosen: None }
}

/// The word with the three other tones on one of its syllables. Empty when that would offer
/// the reading as it changes in speech, or when all tones are neutral.
fn other_tones(rng: &mut Rng, w: &Word) -> Vec<Choice> {
    let spoken = sandhi::apply(&[(w.w.clone(), w.syl.clone())]);
    let mut at: Vec<usize> = (0..w.syl.len()).filter(|i| w.syl[*i].tone != 5 && w.syl[*i].tone == spoken[*i].spoken).collect();
    rng.shuffle(&mut at);
    let Some(i) = at.first().copied() else { return vec![] };
    let tones = (1..=4).filter(|t| *t != w.syl[i].tone);
    tones
        .map(|t| {
            let mut s = w.syl.clone();
            s[i].tone = t;
            Choice { w: w.w.clone(), zy: s.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" "), en: w.en.clone() }
        })
        .collect()
}

/// The ids of the words in the order they come. Words the learner has already had right come
/// first, because a clock helps only with words one knows; then new ones, easy before hard.
pub fn deck<M: 'static>(cx: &mut Cx<M>, early: bool) -> Vec<String> {
    let env = cx.env.clone();
    let met: BTreeSet<String> =
        cx.store.log().iter().filter(|r| r.correct == Some(true)).filter_map(|r| r.note("word").map(String::from)).collect();
    let easy = early && env.words.iter().filter(|w| w.level == 1).count() >= 20;
    let mut all: Vec<&Word> = env.words.iter().filter(|w| !easy || w.level == 1 || met.contains(&w.w)).collect();
    cx.rng.shuffle(&mut all);
    all.sort_by_key(|w| if met.contains(&w.w) { 0 } else { w.level });
    all.into_iter().take(80).map(|w| w.id.clone()).collect()
}
