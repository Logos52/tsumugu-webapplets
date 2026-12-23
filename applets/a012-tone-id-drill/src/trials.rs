use std::collections::BTreeSet;
use ts_kit::prelude::*;

pub const VOICES: usize = 3;

const ALONE: [u8; 8] = [1, 2, 3, 4, 1, 2, 3, 4];
const NEUTRAL: u8 = 5;

const LAST_TONE_IS_SAID_IN_TWO_WAYS: &str = "朋友 學生 先生 衣服 眼睛 地方 早上 晚上 月亮 舒服 耳朵 窗戶 喜歡 嘴巴 知道 名字 東西 \
    意思 便宜 漂亮 鑰匙 覺得 記得 謝謝 太陽 照片 影片 爸爸 媽媽 哥哥 姐姐 弟弟 妹妹 爺爺 奶奶";

const TONE_IS_NOT_CLEAR_IN_MOST_RECORDINGS: &str = "我 你 問題 明年 今年 去年 中文 英文 簡單 海邊 準備 忘記 重要 什麼 椅子 肚子";

const TONE_IS_NOT_CLEAR_IN_THIS_VOICE: [(&str, &str); 3] = [
    ("白龍", "他 她 它 家 說 老師 醫生 西瓜 明天 現在"),
    ("星野", "水 筆 手 腳 打 走 跑 找 洗 小 好 少 門 飯 看 快 會 賣 早餐 晚餐 手機 好喝 台灣 蘋果 字典 下雨 牛奶 開始 睡覺 走路 下課"),
    ("阮草", "緊張 同學 郵局 孩子 桌子 房子 杯子 筷子 車子 褲子 裙子 鞋子 襪子 帽子 鼻子"),
];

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

fn is_one_of(words: &str, w: &str) -> bool {
    words.split(' ').any(|x| x == w)
}

pub fn has_one_usual_tone(w: &Word) -> bool {
    let full = w.syl.iter().filter(|s| s.tone != NEUTRAL).count() as u32;
    let long_enough = match w.syl.len() {
        1 => full == 1,
        n => n == 2,
    };
    long_enough
        && !w.w.ends_with(['一', '不'])
        && !is_one_of(LAST_TONE_IS_SAID_IN_TWO_WAYS, &w.w)
        && tone::others(w).len() + 1 == 4usize.pow(full)
}

pub fn shows_its_tone(w: &str, voice: &str) -> bool {
    !is_one_of(TONE_IS_NOT_CLEAR_IN_MOST_RECORDINGS, w)
        && !TONE_IS_NOT_CLEAR_IN_THIS_VOICE.iter().any(|(v, words)| *v == voice && is_one_of(words, w))
}

pub fn pool(env: &Env) -> Result<Vec<Trial>, Fault> {
    let mut all = Vec::new();
    for w in env.words.iter().filter(|w| has_one_usual_tone(w)) {
        let fits = |a: &&AudioRef| Voice::for_tones(0).fits(a) && shows_its_tone(&w.w, &a.speaker);
        all.extend(w.audio.iter().filter(fits).map(|a| Trial {
            id: w.id.clone(),
            w: w.w.clone(),
            en: w.en.clone(),
            syl: w.syl.clone(),
            voice: a.speaker.clone(),
            url: a.url.clone(),
        }));
    }
    let recordings = || env.words.iter().flat_map(|w| &w.audio);
    let mut voices: BTreeSet<&str> = all.iter().map(|t| t.voice.as_str()).collect();
    if all.is_empty() {
        voices.extend(recordings().filter(|a| Voice::for_tones(0).fits(a)).map(|a| a.speaker.as_str()));
    }
    let voices = voices.len();
    if voices < VOICES && recordings().next().is_some() {
        let what = format!(
            "There are not enough voices. This drill needs recordings of short words with clear tones in at least {VOICES} voices, and this word list has {voices}."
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
