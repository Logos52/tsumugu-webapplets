use std::collections::BTreeSet;
use ts_kit::prelude::*;

pub const VOICES: usize = 3;

const ALONE: [u8; 8] = [1, 2, 3, 4, 1, 2, 3, 4];
const NEUTRAL: u8 = 5;

const LAST_TONE_IS_SAID_IN_TWO_WAYS: [&str; 27] = [
    "朋友", "學生", "先生", "衣服", "眼睛", "地方", "早上", "晚上", "月亮", "舒服", "耳朵", "窗戶", "喜歡", "嘴巴", "知道", "名字", "東西",
    "意思", "便宜", "漂亮", "鑰匙", "覺得", "記得", "謝謝", "太陽", "照片", "影片",
];

const TONE_IS_NOT_CLEAR_IN_THE_RECORDINGS: [&str; 7] = ["我", "你", "問題", "明年", "準備", "忘記", "重要"];

#[derive(Clone, Debug, PartialEq)]
pub struct Trial {
    pub id: String,
    pub w: String,
    pub en: String,
    pub syl: Vec<Syl>,
    pub voice: String,
    pub url: String,
}

impl Trial {
    pub fn tone(&self) -> u8 {
        self.syl.last().map_or(NEUTRAL, |s| s.tone)
    }
    pub fn tones(&self) -> Vec<u8> {
        self.syl.iter().map(|s| s.tone).collect()
    }
    pub fn with_last(&self, tone: u8) -> Vec<Syl> {
        let mut syl = self.syl.clone();
        if let Some(s) = syl.last_mut() {
            s.tone = tone;
        }
        syl
    }
    pub fn clip(&self) -> Clip {
        Clip { text: self.w.clone(), url: self.url.clone() }
    }
    pub fn can_play(&self, env: &Env) -> bool {
        let clip = Some(self.clip());
        env.word(&self.w).is_some_and(|w| (0..w.audio.len()).any(|n| env.say(Voice::for_tones(n), w) == clip))
    }
    pub fn differs_only_in_the_last_tone(&self, o: &Trial) -> bool {
        self.voice == o.voice && self.tone() != o.tone() && self.with_last(o.tone()) == o.syl
    }
    fn same_syllables(&self, o: &Trial) -> bool {
        self.syl.iter().map(|s| &s.base).eq(o.syl.iter().map(|s| &s.base))
    }
}

pub fn has_one_clear_tone(w: &Word) -> bool {
    let full = w.syl.iter().filter(|s| s.tone != NEUTRAL).count() as u32;
    let long_enough = match w.syl.len() {
        1 => full == 1,
        n => n == 2,
    };
    long_enough
        && !w.w.ends_with(['一', '不'])
        && !LAST_TONE_IS_SAID_IN_TWO_WAYS.contains(&w.w.as_str())
        && !TONE_IS_NOT_CLEAR_IN_THE_RECORDINGS.contains(&w.w.as_str())
        && tone::others(w).len() + 1 == 4usize.pow(full)
}

pub fn pool(env: &Env) -> Result<Vec<Trial>, Fault> {
    let mut all = Vec::new();
    for w in env.words.iter().filter(|w| has_one_clear_tone(w)) {
        all.extend(w.audio.iter().filter(|a| Voice::for_tones(0).fits(a)).map(|a| Trial {
            id: w.id.clone(),
            w: w.w.clone(),
            en: w.en.clone(),
            syl: w.syl.clone(),
            voice: a.speaker.clone(),
            url: a.url.clone(),
        }));
    }
    let voices = all.iter().map(|t| &t.voice).collect::<BTreeSet<_>>().len();
    if voices < VOICES && env.words.iter().any(|w| !w.audio.is_empty()) {
        let what = format!(
            "There are not enough voices. This drill needs recordings of short words in at least {VOICES} voices, and this word list has {voices}."
        );
        return Err(Fault::new(ErrorCode::MissingPack, what));
    }
    Ok(all)
}

pub fn round(from: &[&Trial], weak: &[u8], before: &[Trial], rng: &mut Rng) -> Vec<Trial> {
    let mut alone = ALONE;
    rng.shuffle(&mut alone);
    let mut pairs = vec![NEUTRAL, NEUTRAL];
    pairs.extend(weak.iter().take(2));
    rng.shuffle(&mut pairs);

    let mut out: Vec<Trial> = Vec::new();
    for (syllables, tone) in alone.map(|t| (1, t)).into_iter().chain(pairs.into_iter().map(|t| (2, t))) {
        let last = out.last().or(before.last()).map(|t| t.voice.as_str());
        let can = from.iter().filter(|t| Some(t.voice.as_str()) != last && out.iter().all(|o| o.id != t.id));
        let best = can.min_by_key(|t| {
            (
                t.tone() != tone,
                t.syl.len() != syllables,
                out.iter().any(|o| o.same_syllables(t)),
                before.iter().any(|o| o.id == t.id),
                out.iter().filter(|o| o.voice == t.voice).count(),
                rng.next_u64(),
            )
        });
        out.extend(best.map(|t| (*t).clone()));
    }
    out
}

pub fn weakest_first(store: &Store, applet: &str, rng: &mut Rng) -> Vec<u8> {
    let log = store.log();
    let score = |tone: &u8| -> i32 {
        let asked = |r: &&AppletResult| r.detail.as_ref().and_then(|d| d.get("expected")?.as_u64()) == Some(u64::from(*tone));
        let of = log.iter().rev().filter(|r| r.applet == applet).filter(asked).take(10);
        of.map(|r| if r.correct == Some(true) { 1 } else { -2 }).sum()
    };
    let mut all = vec![1, 2, 3, 4];
    rng.shuffle(&mut all);
    all.sort_by_cached_key(score);
    all
}
