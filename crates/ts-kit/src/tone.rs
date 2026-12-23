use ts_audio::contour;
use ts_core::prelude::*;
use ts_lang::{sandhi, script::is_han};

const IN_USE: &str = "期12 究14 危12 息12 識24 髮34 質24 匹13 室34 教14 亞34 企34 微12 突12 績14 擊12 築24 播14 惜12 叔12 夕14 汐14 \
跌12 跡14 寂24 擁13 帆12 淑12 穴24 誼24 框14 卓12 綜14 檔34 諷34 儘34 較34 骨23 蹈34 偽34 拙12 昔12 熄12 錫12 俱14 悄13 載34 傍14 場23 \
樸23 椰12 菌14 鞠12 頗13 暈14 法34國 法34文 法34語 因為24 答12應";

const LIGHT_OR_FULL: &str = "爸爸45 媽媽15 哥哥15 姐姐35 弟弟45 妹妹45 爺爺25 奶奶35 太太45 先生15 小姐35 丈夫15 姑娘25 朋友35 學生15 客人25 \
別人25 眼睛15 耳朵35 嘴巴15 頭髮35 衣服25 窗戶45 東西15 名字45 意思15 事情25 時候45 地方15 早上45 晚上45 太陽25 月亮45 星星15 石頭25 \
行李35 豆腐35 葡萄25 消息25 故事45 知識45 見識45 關係45 生意45 年紀45 態度45 力氣45 脾氣45 運氣45 味道45 護士45 指甲35 咳嗽45 \
休息25 認識45 知道45 喜歡15 覺得25 記得25 謝謝45 告訴45 招呼15 商量25 答應45 漂亮45 便宜25 舒服25 清楚35 明白25 聰明25 客氣45 \
麻煩25 熱鬧45 涼快45 裡面45 外面45 上面45 下面45 前面45 後面45 這裡35 那裡35 哪裡35 起來25 出來25 進來25 回來25 過來25 下來25 出去45 \
進去45 上去45 回去45 過去45 多少35 對不45起 差不45多 差14不多";

pub fn name(tone: u8) -> String {
    if (1..=4).contains(&tone) { format!("tone {tone}") } else { "the neutral tone".into() }
}

pub fn does(tone: u8) -> &'static str {
    match tone {
        1 => "stays high and level",
        2 => "rises from the middle to the top",
        3 => "is low, then rises a little",
        4 => "falls from high to low",
        _ => "is short and light",
    }
}

fn tones_in_use(entry: &str, han: &[char], at: usize) -> Option<Vec<u8>> {
    let letters: Vec<char> = entry.chars().filter(|c| !c.is_ascii_digit()).collect();
    let place = entry.chars().position(|c| c.is_ascii_digit())? - 1;
    let from = at.checked_sub(place)?;
    let here = han.get(from..from + letters.len())? == letters;
    here.then(|| entry.chars().filter_map(|c| c.to_digit(10)).map(|t| t as u8).collect())
}

fn readings_in_use(w: &Word) -> Vec<Vec<Syl>> {
    let han: Vec<char> = w.w.chars().filter(|c| is_han(*c)).collect();
    let mut all = vec![w.syl.clone()];
    if han.len() != w.syl.len() {
        return all;
    }
    for (at, own) in w.syl.iter().enumerate() {
        let entries = IN_USE.split_whitespace().chain(LIGHT_OR_FULL.split_whitespace());
        let known = entries.filter_map(|e| tones_in_use(e, &han, at)).filter(|t| t.contains(&own.tone));
        let written = match han[at] {
            '一' => Some(1),
            '不' => Some(4),
            _ => None,
        };
        for tone in known.flatten().chain(written).filter(|t| *t != own.tone) {
            let more: Vec<Vec<Syl>> = all.iter().map(|r| with(r, at, tone)).collect();
            all.extend(more);
        }
    }
    all
}

fn as_spoken(w: &Word, read: &[Syl]) -> Vec<Syl> {
    let spoken = sandhi::apply(&[(w.w.clone(), read.to_vec())]);
    read.iter().zip(spoken).map(|(s, t)| Syl { tone: t.spoken, ..s.clone() }).collect()
}

pub fn has_one_reading(w: &Word) -> bool {
    readings_in_use(w).len() == 1 && as_spoken(w, &w.syl) == w.syl
}

pub fn is_wrong(w: &Word, read: &[Syl]) -> bool {
    let fits = |own: &Vec<Syl>| {
        let spoken = as_spoken(w, own);
        read.len() == own.len() && read.iter().zip(own.iter().zip(&spoken)).all(|(r, (a, b))| r == a || r == b)
    };
    !readings_in_use(w).iter().any(fits)
}

pub fn sounds_right(w: &Word, read: &[Syl]) -> bool {
    let heard = as_spoken(w, read);
    readings_in_use(w).iter().any(|own| as_spoken(w, own) == heard)
}

fn is_clearly_wrong(w: &Word, read: &[Syl]) -> bool {
    is_wrong(w, read) && !sounds_right(w, read)
}

fn with(read: &[Syl], at: usize, tone: u8) -> Vec<Syl> {
    let mut read = read.to_vec();
    read[at].tone = tone;
    read
}

fn full(w: &Word) -> Vec<usize> {
    (0..w.syl.len()).filter(|i| w.syl[*i].tone != 5).collect()
}

pub fn others(w: &Word) -> Vec<Vec<Syl>> {
    let mut all = vec![w.syl.clone()];
    for at in full(w).into_iter().take(3) {
        all = all.iter().flat_map(|r| (1..=4).map(move |t| with(r, at, t))).collect();
    }
    all.retain(|r| is_clearly_wrong(w, r));
    all
}

pub fn others_in_one_place(rng: &mut Rng, w: &Word) -> Vec<Vec<Syl>> {
    let mut places = full(w);
    rng.shuffle(&mut places);
    let three = |at: usize| (1..=4).filter(|t| *t != w.syl[at].tone).map(|t| with(&w.syl, at, t)).collect::<Vec<_>>();
    places.into_iter().map(three).find(|all| all.iter().all(|r| is_clearly_wrong(w, r))).unwrap_or_else(|| {
        let mut any = others(w);
        rng.shuffle(&mut any);
        any.truncate(3);
        any
    })
}

const SPACE: f32 = 0.1;

fn lines(tones: &[u8]) -> Vec<Vec<Pt>> {
    if let [t] = tones
        && !(1..=4).contains(t)
    {
        return vec![vec![[0.36, 3.0], [0.64, 3.0]]];
    }
    contour::word(tones).into_iter().map(|s| s.pts).collect()
}

pub fn shape<M>(tones: &[u8], w: f32, h: f32) -> Node<M> {
    const EDGE: f32 = 4.5;
    let space = if tones.len() > 1 { SPACE / tones.len() as f32 } else { 0.0 };
    let at = |[x, y]: Pt| format!("{:.1} {:.1}", EDGE + x * (w - 2.0 * EDGE), h - EDGE - (y - 1.0) / 4.0 * (h - 2.0 * EDGE));
    let line = |l: Vec<Pt>| {
        let (from, to) = (l[0][0], l[l.len() - 1][0]);
        let k = if to > from { (to - from - space).max(0.0) / (to - from) } else { 1.0 };
        let pts = l.into_iter().map(|[x, y]| at([from + (x - from) * k, y]));
        format!("M{}", pts.collect::<Vec<_>>().join("L"))
    };
    let d: String = lines(tones).into_iter().map(line).collect();
    svg(w, h).class("shape").attr("width", format!("{w}")).attr("height", format!("{h}")).hidden_from_readers().kid(sv("path").attr("d", d))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Sound,
    Yours,
    Change,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pen {
    now: Option<(Part, f64, f64)>,
    done: f32,
}

impl Pen {
    pub fn draw(&mut self, what: Part, now: f64, ms: f64) {
        *self = Pen { now: Some((what, now, ms)), done: 0.0 };
    }
    pub fn moves(&self) -> bool {
        self.now.is_some()
    }
    pub fn tick(&mut self, now: f64) {
        if let Some((_, since, ms)) = self.now {
            self.done = ((now - since) / ms).clamp(0.0, 1.0) as f32;
            if self.done >= 1.0 {
                self.now = None;
            }
        }
    }
    fn part(&self, what: Part) -> f32 {
        match self.now {
            Some((w, _, _)) if w == what => self.done,
            _ => 1.0,
        }
    }
}

pub struct Chart<'a> {
    tones: &'a [u8],
    written: Option<&'a [u8]>,
    yours: Option<&'a [u8]>,
    from: usize,
    named: bool,
}

pub fn chart(tones: &[u8]) -> Chart<'_> {
    Chart { tones, written: None, yours: None, from: 0, named: false }
}

impl<'a> Chart<'a> {
    pub fn written(mut self, tones: &'a [u8]) -> Self {
        self.written = (tones != self.tones && tones.len() == self.tones.len()).then_some(tones);
        self
    }
    pub fn yours(mut self, tones: &'a [u8]) -> Self {
        self.yours = (tones != self.tones).then_some(tones);
        self
    }
    pub fn only_the_last(mut self) -> Self {
        self.from = self.tones.len().saturating_sub(1);
        self
    }
    pub fn named(mut self) -> Self {
        self.named = true;
        self
    }

    pub fn view<M>(&self, pen: &Pen) -> Node<M> {
        const W: f32 = 420.0;
        const LEFT: f32 = 46.0;
        const STEP: f32 = 26.0;
        const TOP: f32 = 20.0;
        let low = TOP + 4.0 * STEP;
        let at = |[x, y]: Pt| [LEFT + 18.0 + x * (W - LEFT - 36.0), low - (y - 1.0) * STEP];
        let mut ops: Vec<Draw> = (0..5)
            .map(|l| Draw::line(vec![[LEFT, low - l as f32 * STEP], [W - 2.0, low - l as f32 * STEP]], Ink::Grid, 1.0).alpha(0.6))
            .collect();
        ops.push(Draw::text([LEFT - 8.0, TOP], "high", 14.0, Ink::Muted).align(Align::Right));
        ops.push(Draw::text([LEFT - 8.0, low], "low", 14.0, Ink::Muted).align(Align::Right));
        let shown = |l: Vec<Pt>, part: f32| -> Vec<Pt> { l.into_iter().filter(|p| p[0] <= part + 1e-3).map(at).collect() };

        for l in self.written.into_iter().flat_map(lines) {
            ops.push(Draw::dashed(shown(l, 1.0), Ink::Muted, 4.0, 8.0, 7.0));
        }
        for l in self.yours.into_iter().flat_map(|t| lines(t).into_iter().skip(self.from)) {
            let l = shown(l, pen.part(Part::Yours));
            if l.len() > 1 {
                ops.push(Draw::dashed(l, Ink::Bad, 5.0, 9.0, 8.0));
            }
        }
        let change = pen.part(Part::Change);
        let change = change * change * (3.0 - 2.0 * change);
        for (i, (a, b)) in lines(self.written.unwrap_or(self.tones)).into_iter().zip(lines(self.tones)).enumerate() {
            let l = a.iter().zip(&b).map(|(a, b)| [b[0], a[1] + (b[1] - a[1]) * change]).collect();
            let l = shown(l, pen.part(Part::Sound));
            if l.len() > 1 {
                ops.push(Draw::line(l, if i < self.from { Ink::Faint } else { Ink::Ok }, 8.0));
            }
        }
        if self.named {
            for (l, t) in lines(self.tones).iter().zip(self.tones) {
                let x = at([(l[0][0] + l[l.len() - 1][0]) / 2.0, 1.0])[0];
                let name = if (1..=4).contains(t) { format!("tone {t}") } else { "neutral".into() };
                ops.push(Draw::text([x, low + 28.0], name, 15.0, Ink::Ok));
            }
        }
        canvas(W, low + if self.named { 46.0 } else { TOP }, ops).class("tone-chart").aria(self.said())
    }

    fn said(&self) -> String {
        let list = |tones: &[u8]| {
            let all: Vec<String> = tones.iter().skip(self.from).map(|t| format!("{}, which {}", name(*t), does(*t))).collect();
            all.join("; then ")
        };
        let mut said = format!("The sound: {}.", list(self.tones));
        if let Some(t) = self.written {
            said += &format!(" In the dictionary: {}.", list(t));
        }
        if let Some(t) = self.yours {
            said += &format!(" Your answer: {}.", list(t));
        }
        said
    }

    pub fn legend<M>(&self, sound: &'static str) -> Node<M> {
        when(self.written.is_some() || self.yours.is_some(), || {
            div()
                .class("legend")
                .hidden_from_readers()
                .kid(span().text(sound))
                .kid(when(self.written.is_some(), || span().class("written").text("dictionary")))
                .kid(when(self.yours.is_some(), || span().class("yours").text("your answer")))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ts_lang::syllable::parse_pinyin;

    fn word(w: &str, py: &str) -> Word {
        Word { w: w.into(), syl: parse_pinyin(py).unwrap(), ..Word::default() }
    }
    fn read(all: &[Vec<Syl>]) -> Vec<String> {
        all.iter().map(|r| r.iter().map(Syl::pinyin_number).collect::<Vec<_>>().join(" ")).collect()
    }

    #[test]
    fn a_tone_that_some_speakers_use_is_never_a_wrong_answer() {
        for (w, py, never) in [
            ("星期", "xīng qí", "xing1 qi1"),
            ("研究", "yán jiù", "yan2 jiu1"),
            ("學期", "xué qí", "xue2 qi1"),
            ("老闆", "lǎo bǎn", "lao2 ban3"),
            ("不是", "bù shì", "bu2 shi4"),
            ("教室", "jiào shì", "jiao4 shi3"),
            ("法國", "fà guó", "fa3 guo2"),
            ("亞洲", "yà zhōu", "ya3 zhou1"),
            ("因為", "yīn wèi", "yin1 wei2"),
            ("一起", "yì qǐ", "yi1 qi3"),
            ("不客氣", "bú kè qì", "bu4 ke4 qi4"),
            ("牛奶", "niú nǎi", "niu3 nai3"),
        ] {
            let all = read(&others(&word(w, py)));
            assert!(all.len() > 3, "{w}: {all:?}");
            assert!(!all.contains(&never.to_string()), "{w}: {never}");
            for seed in 0..20 {
                let three = read(&others_in_one_place(&mut Rng::new(seed), &word(w, py)));
                assert_eq!(three.len(), 3, "{w}: {three:?}");
                assert!(!three.contains(&never.to_string()), "{w}: {never}");
            }
        }
    }

    #[test]
    fn a_wrong_syllable_is_wrong_beside_one_that_varies() {
        for (w, py, wrong) in [
            ("星期", "xīng qí", "xing4 qi1"),
            ("星期", "xīng qí", "xing1 qi1 ma1"),
            ("星期", "xīng qí", "xing1"),
            ("教室", "jiào shì", "jiao2 shi3"),
            ("方法", "fāng fǎ", "fang1 fa4"),
            ("牛奶", "niú nǎi", "niu3 nai3"),
        ] {
            assert!(is_wrong(&word(w, py), &parse_pinyin(wrong).unwrap()), "{w} {wrong}");
        }
        for (w, py, right) in
            [("我很好", "wǒ hěn hǎo", "wo3 hen2 hao3"), ("我很好", "wǒ hěn hǎo", "wo2 hen2 hao3"), ("星期", "xīng qī", "xing1 qi2")]
        {
            assert!(!is_wrong(&word(w, py), &parse_pinyin(right).unwrap()), "{w} {right}");
        }
        for (w, py, one) in [("牛奶", "niú nǎi", true), ("星期", "xīng qí", false), ("你好", "nǐ hǎo", false), ("不是", "bù shì", false)]
        {
            assert_eq!(has_one_reading(&word(w, py)), one, "{w}");
        }
        for (w, py, also) in [
            ("學生", "xué shēng", "xue2 sheng5"),
            ("洗衣服", "xǐ yī fú", "xi3 yi1 fu5"),
            ("對不起", "duì bù qǐ", "dui4 bu5 qi3"),
            ("看起來", "kàn qǐ lái", "kan4 qi3 lai5"),
            ("謝謝", "xiè xie", "xie4 xie4"),
            ("名字", "míng zi", "ming2 zi4"),
        ] {
            let w = word(w, py);
            assert!(!is_wrong(&w, &parse_pinyin(also).unwrap()) && !has_one_reading(&w), "{also}");
        }
        assert!(is_wrong(&word("老師", "lǎo shī"), &parse_pinyin("lao3 shi5").unwrap()));
        assert!(is_wrong(&word("謝謝", "xiè xie"), &parse_pinyin("xie5 xie4").unwrap()));
        assert!(sounds_right(&word("牛奶", "niú nǎi"), &parse_pinyin("niu3 nai3").unwrap()));
        assert!(!sounds_right(&word("牛奶", "niú nǎi"), &parse_pinyin("niu4 nai3").unwrap()));
    }

    #[test]
    fn neutral_syllables_stay_as_they_are() {
        let w = word("東西", "dōng xi");
        assert_eq!(read(&others(&w)), ["dong2 xi5", "dong3 xi5", "dong4 xi5"]);
        assert!(others(&word("嗎", "ma")).is_empty());
        assert!(others_in_one_place(&mut Rng::new(1), &word("嗎", "ma")).is_empty());
    }

    #[test]
    fn the_pen_draws_from_left_to_right_and_stops() {
        let points = |pen: &Pen| -> usize {
            let n: Node<()> = chart(&[2, 4]).yours(&[2, 3]).view(pen);
            let c = n.el().and_then(|e| e.canvas.clone()).unwrap();
            c.ops.iter().filter_map(|d| if let Draw::Line { pts, ink: Ink::Ok, .. } = d { Some(pts.len()) } else { None }).sum()
        };
        let mut pen = Pen::default();
        let all = points(&pen);
        pen.draw(Part::Sound, 0.0, 400.0);
        assert_eq!(points(&pen), 0);
        pen.tick(200.0);
        assert!(points(&pen) > 0 && points(&pen) < all && pen.moves());
        pen.tick(400.0);
        assert!(points(&pen) == all && !pen.moves());
    }
}
