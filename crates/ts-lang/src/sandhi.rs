use crate::script::is_han;
use crate::syllable::Syl;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    ThirdThird,

    Yi,

    Bu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spoken {
    pub citation: u8,
    pub spoken: u8,

    pub rule: Option<Rule>,
}

struct Unit<'a> {
    ch: Option<char>,
    syl: &'a Syl,
    word: usize,

    at: usize,

    len: usize,
}

const DIGITS: &str = "〇零一二三四五六七八九十";

const DETERMINERS: &str = "這那哪每某另同任上下前後有";

const YI_FIRST: [&str; 3] = ["數一數二", "說一不二", "一不做"];
const YI_FOURTH: &str = "一五一十";

const BU_FIXED: &str = "甜不辣";

const FIXED_BEFORE_YI: &str = "統唯專單";

const NEUTRAL_FROM_FOURTH: &str = "個是去上下過見不";

const PREFIXES: &str = "小老紙母女很";

const PREFIX_WORDS: [&str; 17] = [
    "小組", "小姐", "小鬼", "小腿", "小米", "小丑", "小島", "小品", "小雨", "老虎", "老鼠", "老闆", "老手", "女子", "女友", "母語", "母女",
];

pub fn apply(words: &[(String, Vec<Syl>)]) -> Vec<Spoken> {
    let mut out = Vec::new();
    for phrase in words.split(|(_, syls)| syls.is_empty()) {
        out.extend(apply_phrase(phrase));
    }
    out
}

fn apply_phrase(words: &[(String, Vec<Syl>)]) -> Vec<Spoken> {
    let mut units = Vec::new();
    for (word, (text, syls)) in words.iter().enumerate() {
        let chars: Vec<char> = text.chars().filter(|c| is_han(*c)).collect();
        let aligned = chars.len() == syls.len();
        for (at, syl) in syls.iter().enumerate() {
            let ch = if aligned { chars.get(at).copied() } else { None };
            units.push(Unit { ch, syl, word, at, len: syls.len() });
        }
    }
    let mut out: Vec<Spoken> = units.iter().map(|u| Spoken { citation: u.syl.tone, spoken: u.syl.tone, rule: None }).collect();
    for (i, u) in units.iter().enumerate() {
        let (spoken, rule) = match (u.ch, u.syl.tone) {
            (Some('一'), 1) => (yi(&units, i), Rule::Yi),
            (Some('不'), 4) if inside(&units, i, BU_FIXED) => continue,
            (Some('不'), 4) if units.get(i + 1).map(full_tone) == Some(4) => (2, Rule::Bu),
            _ => continue,
        };
        if spoken != u.syl.tone {
            out[i] = Spoken { citation: u.syl.tone, spoken, rule: Some(rule) };
        }
    }

    let full: Vec<usize> = (0..units.len()).filter(|i| units[*i].syl.base != "r").collect();
    for run in full.chunk_by(|a, b| units[*a].syl.tone == 3 && units[*b].syl.tone == 3) {
        if run.len() > 1 {
            let run_units: Vec<&Unit> = run.iter().map(|i| &units[*i]).collect();
            for i in third_tones(&run_units) {
                out[run[i]].spoken = 2;
                out[run[i]].rule = Some(Rule::ThirdThird);
            }
        }
    }
    out
}

fn inside(units: &[Unit], i: usize, idiom: &str) -> bool {
    let len = idiom.chars().count();
    (0..len).any(|before| {
        i.checked_sub(before)
            .and_then(|start| units.get(start..start + len))
            .is_some_and(|u| idiom.chars().eq(u.iter().filter_map(|u| u.ch)))
    })
}

fn full_tone(u: &Unit) -> u8 {
    match u.ch {
        Some(c) if u.syl.tone == 5 && NEUTRAL_FROM_FOURTH.contains(c) => 4,
        _ => u.syl.tone,
    }
}

fn yi(units: &[Unit], i: usize) -> u8 {
    let here = &units[i];
    let ch = |j: Option<usize>| j.and_then(|j| units.get(j)).and_then(|u| u.ch);
    let back = |n: usize| i.checked_sub(n);
    let (prev, next) = (ch(back(1)), ch(Some(i + 1)));
    let among = |c: Option<char>, set: &str| c.is_some_and(|c| set.contains(c));
    let Some(following) = units.get(i + 1) else {
        return 1;
    };
    let in_word = here.at > 0;
    let ends_word = here.at + 1 == here.len;

    if inside(units, i, YI_FOURTH) {
        return 4;
    }
    if YI_FIRST.iter().any(|idiom| inside(units, i, idiom)) {
        return 1;
    }
    if prev == Some('第') || (in_word && prev == Some('初')) {
        return 1;
    }

    if (among(prev, DIGITS) && (in_word || ends_word)) || among(next, DIGITS) {
        return 1;
    }
    if matches!(next, Some('月' | '號' | '樓')) || (next == Some('日') && prev == Some('月')) {
        return 1;
    }
    if next == Some('年') && ch(Some(i + 2)) == Some('級') {
        return 1;
    }
    if in_word {
        let wan_yi = prev == Some('萬') && here.at == 1 && !among(next, "百千萬億");
        if among(prev, FIXED_BEFORE_YI) || wan_yi {
            return 1;
        }
        if ends_word && !among(prev, DETERMINERS) {
            return 1;
        }
    } else if ends_word && among(prev, "期拜週") {
        return 1;
    }

    if prev.is_some() && prev == next && ch(back(2)) != Some('一') {
        return 5;
    }
    match full_tone(following) {
        4 => 2,
        1..=3 => 4,
        _ => 1,
    }
}

fn third_tones(run: &[&Unit]) -> Vec<usize> {
    let mut groups: Vec<usize> = Vec::new();
    let mut loose = 0;
    let close = |groups: &mut Vec<usize>, loose: &mut usize| {
        groups.extend((*loose % 2 == 1).then_some(1));
        groups.extend(std::iter::repeat_n(2, *loose / 2));
        *loose = 0;
    };
    for piece in run.chunk_by(|a, b| a.word == b.word) {
        let mut left = piece.len();
        if left == 3 && starts_with_prefix(piece) {
            loose += 1;
            left = 2;
        }
        if left == 1 {
            loose += 1;
            continue;
        }
        close(&mut groups, &mut loose);
        while left > 3 {
            groups.push(2);
            left -= 2;
        }
        groups.push(left);
    }
    close(&mut groups, &mut loose);

    let mut changed = vec![false; run.len()];
    let mut end = run.len();
    for len in groups.into_iter().rev() {
        let start = end - len;
        changed[start..end - 1].fill(true);
        if end < run.len() && !changed[end] {
            changed[end - 1] = true;
        }
        end = start;
    }
    (0..run.len()).filter(|i| changed[*i]).collect()
}

fn starts_with_prefix(piece: &[&Unit]) -> bool {
    let (Some(a), Some(b), Some(c)) = (piece[0].ch, piece[1].ch, piece[2].ch) else {
        return false;
    };
    let word = |pair: [char; 2]| PREFIX_WORDS.iter().any(|w| w.chars().eq(pair));
    !word([a, b]) && (PREFIXES.contains(a) || word([b, c]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syllable::parse_pinyin;

    fn spoken(s: &str) -> Vec<Spoken> {
        let words: Vec<_> = s
            .split(' ')
            .map(|w| match w.split_once('=') {
                Some((w, p)) => (w.to_string(), parse_pinyin(p).unwrap()),
                None => (w.to_string(), Vec::new()),
            })
            .collect();
        apply(&words)
    }
    fn tones(s: &str) -> String {
        spoken(s).iter().map(|t| t.spoken.to_string()).collect()
    }

    #[test]
    fn two_third_tones() {
        assert_eq!(tones("你好=nǐhǎo"), "23");
        assert_eq!(tones("水果=shuǐguǒ"), "23");
        assert_eq!(tones("很=hěn 好=hǎo"), "23");
        assert_eq!(tones("你=nǐ ， 好=hǎo"), "33");
        assert_eq!(tones("老師=lǎoshī"), "31");
        let s = spoken("你好=nǐhǎo");
        assert_eq!(s[0], Spoken { citation: 3, spoken: 2, rule: Some(Rule::ThirdThird) });
        assert_eq!(s[1], Spoken { citation: 3, spoken: 3, rule: None });
    }

    #[test]
    fn longer_runs_follow_the_words() {
        assert_eq!(tones("很=hěn 勇敢=yǒnggǎn"), "323");
        assert_eq!(tones("我=wǒ 很=hěn 好=hǎo"), "323");
        assert_eq!(tones("我=wǒ 很好=hěnhǎo"), "323");
        assert_eq!(tones("展覽館=zhǎnlǎnguǎn"), "223");
        assert_eq!(tones("展覽=zhǎnlǎn 館=guǎn"), "223");
        assert_eq!(tones("小老虎=xiǎolǎohǔ"), "323");
        assert_eq!(tones("小組長=xiǎozǔzhǎng"), "223");
        assert_eq!(tones("李小姐=lǐxiǎojiě"), "323");
        assert_eq!(tones("米老鼠=mǐlǎoshǔ"), "323");
        assert_eq!(tones("洗手間=xǐshǒujiān"), "231");
        assert_eq!(tones("總統府=zǒngtǒngfǔ"), "223");
        assert_eq!(tones("我=wǒ 也=yě 很=hěn 好=hǎo"), "2323");
        assert_eq!(tones("你=nǐ 有=yǒu 水果=shuǐguǒ"), "2323");
        assert_eq!(tones("老虎=lǎohǔ 很=hěn 勇敢=yǒnggǎn"), "22323");
        assert_eq!(tones("我=wǒ 想=xiǎng 喝=hē 水=shuǐ"), "2313");
        assert_eq!(tones("我=wǒ 很=hěn 喜歡=xǐhuān"), "3231");
    }

    #[test]
    fn the_er_suffix_does_not_separate_third_tones() {
        assert_eq!(tones("哪兒=nǎr 有=yǒu 水=shuǐ"), "3523");
        assert_eq!(tones("哪兒=nǎr 有=yǒu"), "253");
        assert_eq!(tones("一點兒=yīdiǎnr 水=shuǐ"), "4253");
        assert_eq!(tones("一會兒=yīhuǐr"), "435");
    }

    #[test]
    fn no_third_tone_is_left_before_another() {
        for cut in 0..16u32 {
            let mut words = vec![(String::new(), Vec::new())];
            for i in 0..5 {
                if i > 0 && cut & (1 << (i - 1)) != 0 {
                    words.push((String::new(), Vec::new()));
                }
                let w = words.last_mut().unwrap();
                w.0.push('好');
                w.1.push(Syl::new("hao", 3).unwrap());
            }
            let t: Vec<u8> = apply(&words).iter().map(|s| s.spoken).collect();
            assert!(!t.windows(2).any(|w| w == [3, 3]), "{cut:b} {t:?}");
            assert_eq!(t[4], 3);
        }
    }

    #[test]
    fn yi_before_each_tone() {
        assert_eq!(tones("一=yī 天=tiān"), "41");
        assert_eq!(tones("一=yī 年=nián"), "42");
        assert_eq!(tones("一點=yīdiǎn"), "43");
        assert_eq!(tones("一定=yīdìng"), "24");
        assert_eq!(tones("一=yī 個=ge"), "25");
        assert_eq!(tones("這=zhè 一=yī 個=ge"), "425");
        assert_eq!(tones("這一=zhèyī 次=cì"), "424");
        assert_eq!(tones("一百=yībǎi"), "43");
        assert_eq!(tones("一=yī 不=bù 小心=xiǎoxīn"), "2431");
        assert_eq!(spoken("一樣=yīyàng")[0].rule, Some(Rule::Yi));

        assert_eq!(tones("衣架=yījià"), "14");
    }

    #[test]
    fn yi_keeps_its_tone() {
        for (s, t) in [
            ("一=yī", "1"),
            ("第一=dìyī 課=kè", "414"),
            ("第=dì 一=yī 次=cì", "414"),
            ("星期一=xīngqíyī 下午=xiàwǔ", "12143"),
            ("星期=xīngqí 一=yī 見=jiàn", "1214"),
            ("一=yī 二=èr 三=sān", "141"),
            ("十一=shíyī 個=ge", "215"),
            ("二十一=èrshíyī 歲=suì", "4214"),
            ("一月=yīyuè 一=yī 日=rì", "1414"),
            ("一號=yīhào", "14"),
            ("一樓=yīlóu", "12"),
            ("一年級=yīniánjí", "122"),
            ("初一=chūyī", "11"),
            ("萬一=wànyī 下雨=xiàyǔ", "4143"),
            ("統一發票=tǒngyīfāpiào", "3114"),
            ("唯一=wéiyī 的=de", "215"),
            ("一一=yīyī 說明=shuōmíng", "1112"),
        ] {
            assert_eq!(tones(s), t, "{s}");
        }
    }

    #[test]
    fn yi_in_numbers_and_after_numbers() {
        assert_eq!(tones("一萬=yīwàn 一千=yīqiān"), "2441");
        assert_eq!(tones("十=shí 一起=yīqǐ"), "243");
        assert_eq!(tones("一百一十=yībǎiyīshí"), "4312");
    }

    #[test]
    fn yi_between_repeated_words() {
        assert_eq!(tones("看一看=kànyīkàn"), "454");
        assert_eq!(tones("想=xiǎng 一=yī 想=xiǎng"), "353");
        assert_eq!(tones("一天=yītiān 一天=yītiān"), "4141");
        assert_eq!(tones("一步=yībù 一步=yībù"), "2424");
        assert_eq!(tones("等=děng 一=yī 等=děng"), "353");
    }

    #[test]
    fn idioms_with_yi_as_the_dictionary_prints_them() {
        assert_eq!(tones("數一數二=shǔyīshǔèr"), "3134");
        assert_eq!(tones("說一不二=shuōyībùèr"), "1124");
        assert_eq!(tones("一不做=yībùzuò ， 二不休=èrbùxiū"), "124441");
        assert_eq!(tones("一五一十=yīwǔyīshí"), "4342");
        assert_eq!(tones("一乾二淨=yīgān'èrjìng"), "4144");
        assert_eq!(tones("一=yī 不小心=buxiǎoxīn"), "2531");
    }

    #[test]
    fn bu() {
        assert_eq!(tones("不=bù 是=shì"), "24");
        assert_eq!(tones("不要=bùyào"), "24");
        assert_eq!(tones("不=bù 好=hǎo"), "43");
        assert_eq!(tones("不=bù 吃=chī"), "41");
        assert_eq!(tones("不=bù"), "4");
        assert_eq!(tones("不一定=bùyīdìng"), "424");
        assert_eq!(tones("看不見=kànbùjiàn"), "424");
        assert_eq!(tones("對=duì 不=bù 對=duì"), "424");
        assert_eq!(spoken("不會=bùhuì")[0], Spoken { citation: 4, spoken: 2, rule: Some(Rule::Bu) });

        assert_eq!(tones("甜不辣=tiánbùlà"), "244");

        assert_eq!(tones("布料=bùliào"), "44");
    }

    #[test]
    fn one_entry_for_each_syllable() {
        assert_eq!(spoken("你=nǐ ， 我=wǒ 這兒=zhèr 。").len(), 4);
        assert_eq!(apply(&[]), []);
    }
}
