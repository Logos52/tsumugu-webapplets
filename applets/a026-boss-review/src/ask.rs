//! The question for one review, with its wrong answers.

use crate::set::noun;
use ts_kit::lang::{sandhi, syllable::parse_zhuyin};
use ts_kit::packs::{Classifier, ClassifierPack};
use ts_kit::prelude::*;

const WRONG: usize = 3;

/// One answer to choose from. Which part of it is shown depends on the question.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub w: String,
    /// Zhuyin, syllables separated by a space.
    pub zy: String,
    pub en: String,
}

impl Answer {
    fn new(w: &str, syl: &[Syl], en: &str) -> Answer {
        Answer { w: w.into(), zy: syl.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" "), en: en.into() }
    }
    pub fn syl(&self) -> Vec<Syl> {
        parse_zhuyin(&self.zy).unwrap_or_default()
    }
    pub fn reading(&self, ruby: Ruby) -> String {
        if ruby.always() == Ruby::Pinyin { self.syl().iter().map(Syl::pinyin).collect::<Vec<_>>().join(" ") } else { self.zy.clone() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub answers: Vec<Answer>,
    pub right: usize,
    pub chosen: Option<usize>,
}

impl Question {
    pub fn new(rng: &mut Rng, env: &Env, pack: &ClassifierPack, w: &Word, what: Recall) -> Question {
        let plain = |o: &Word| Answer::new(&o.w, &o.syl, &o.en);
        let (right, wrong) = match what {
            Recall::Sound => (plain(w), pick::confusable(rng, env, w, WRONG).iter().map(plain).collect()),
            Recall::Form => {
                // With answers of the same length the number of characters gives nothing away.
                let n = w.w.chars().count();
                let mut all = pick::others(rng, env, w, 40);
                all.sort_by_key(|o| o.w.chars().count().abs_diff(n));
                all.truncate(WRONG);
                (plain(w), all.iter().map(plain).collect())
            }
            Recall::Tone => {
                let mut all = other_tones(w);
                rng.shuffle(&mut all);
                all.truncate(WRONG);
                (plain(w), all.iter().map(|s| Answer::new(&w.w, s, &w.en)).collect())
            }
            Recall::Measure => {
                let of = |c: &Classifier| Answer::new(&c.w, &zh::syl(env, &c.w), &c.en);
                let best = noun(pack, &w.w).and_then(|n| pack.classifiers.iter().find(|c| c.w == n.accept[0]));
                let mut all = wrong_measures(pack, w);
                rng.shuffle(&mut all);
                (best.map(of).unwrap_or_default(), all.into_iter().take(WRONG).map(of).collect())
            }
            _ => (plain(w), pick::others(rng, env, w, WRONG).iter().map(plain).collect()),
        };
        let (answers, right) = pick::mix(rng, right, wrong);
        Question { answers, right, chosen: None }
    }
    pub fn is_right(&self) -> bool {
        self.chosen == Some(self.right)
    }
}

/// The same syllables with other tones. Neutral syllables stay as they are, because many of
/// them are also said with a full tone. The tones the word has in speech are left out, too:
/// 老闆 is written with two third tones and said with a second and a third.
pub fn other_tones(w: &Word) -> Vec<Vec<Syl>> {
    let spoken: Vec<u8> = sandhi::apply(&[(w.w.clone(), w.syl.clone())]).iter().map(|s| s.spoken).collect();
    let mut all: Vec<Vec<Syl>> = vec![w.syl.clone()];
    // Three syllables already give more than enough to choose from.
    for i in (0..w.syl.len()).filter(|i| w.syl[*i].tone < 5).take(3) {
        all = all
            .iter()
            .flat_map(|s| {
                (1..=4).map(move |tone| {
                    let mut s = s.clone();
                    s[i].tone = tone;
                    s
                })
            })
            .collect();
    }
    all.retain(|s| *s != w.syl && s.iter().map(|x| x.tone).ne(spoken.iter().copied()));
    all
}

/// Measure words that fit many nouns in some situation, so calling one of them wrong would
/// teach something false.
const ALWAYS_POSSIBLE: [&str; 3] = ["個", "位", "份"];

/// Measure words that count much the same things. When one of a group is right, the others
/// are not offered as wrong answers.
const ALIKE: [&[&str]; 8] = [
    &["杯", "瓶", "碗", "塊", "片", "顆"],
    &["間", "家", "棟", "座"],
    &["棵", "朵", "顆"],
    &["台", "輛", "架", "部"],
    &["把", "支", "枝", "根", "條", "隻"],
    &["件", "條"],
    &["張", "片", "封", "本", "部"],
    &["雙", "隻"],
];

/// More that can be said of one noun, such as a slice of fish.
const ALSO: [(&str, &[&str]); 12] = [
    ("魚", &["片", "塊"]),
    ("雞", &["片", "塊"]),
    ("杯子", &["隻"]),
    ("碗", &["隻"]),
    ("沙發", &["座"]),
    ("毛巾", &["塊"]),
    ("眼睛", &["顆"]),
    ("電影", &["片"]),
    ("影片", &["片"]),
    ("信", &["件"]),
    ("電子郵件", &["件"]),
    ("花", &["把"]),
];

/// The measure words that are clearly wrong for this noun.
pub fn wrong_measures<'a>(pack: &'a ClassifierPack, w: &Word) -> Vec<&'a Classifier> {
    let mut fit: BTreeSet<&str> = w.mw.iter().map(String::as_str).chain(ALWAYS_POSSIBLE).collect();
    let accept: Vec<&str> = noun(pack, &w.w).map(|n| n.accept.iter().map(String::as_str).collect()).unwrap_or_default();
    for group in ALIKE.iter().filter(|g| g.iter().any(|c| accept.contains(c))) {
        fit.extend(*group);
    }
    fit.extend(accept);
    fit.extend(ALSO.iter().filter(|(n, _)| *n == w.w).flat_map(|(_, c)| *c));
    pack.classifiers.iter().filter(|c| !fit.contains(c.w.as_str())).collect()
}
