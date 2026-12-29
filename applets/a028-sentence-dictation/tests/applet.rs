use a028_sentence_dictation::marking::{self, Count, Got, Kind};
use a028_sentence_dictation::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::{bare, text};
use ts_kit::prelude::*;

type Host = TestHost<App>;
const FIELD: &str = "What do you hear?";

fn answer(h: &Host) -> String {
    bare(&h.app().sentence().t)
}
fn syllables(h: &Host) -> Vec<Syl> {
    marking::wants(&h.env(), &h.app().sentence().t).into_iter().map(|w| w.syl.unwrap()).collect()
}
fn zhuyin(h: &Host) -> String {
    syllables(h).iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" ")
}
fn pinyin(h: &Host) -> String {
    syllables(h).iter().map(Syl::pinyin).collect::<Vec<_>>().join(" ")
}
fn marks(h: &Host, id: &str, typed: &str) -> Vec<(Option<char>, Kind)> {
    let want = marking::wants(&h.env(), &h.app().pack[id].t);
    let m = marking::mark(&want, &marking::gots(typed, &want), &marking::readings(&h.env()));
    m.into_iter().map(|m| (m.want.map(|w| w.c), m.kind)).collect()
}
fn replays(h: &Host) -> Value {
    h.last().detail.as_ref().unwrap()["replays"].clone()
}
fn all_right(h: &Host, id: &str, typed: &str) -> bool {
    marks(h, id, typed).iter().all(|m| m.1 == Kind::Right)
}
fn only(id: &str) -> Host {
    let pack = std::fs::read_to_string(ts_kit::host::root().join("packs/sentences.json")).unwrap();
    let mut pack: Value = serde_json::from_str(&pack).unwrap();
    pack["sentences"].as_array_mut().unwrap().retain(|s| s["id"] == id);
    let mut h = Host::with_pack("sentences", Some(&pack.to_string()));
    h.click("Start");
    h
}
fn typed(h: &mut Host, text: &str) {
    h.type_into(FIELD, text);
    h.key("Enter");
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.settle(6000.0);
        let right = answer(h);
        match n {
            0 => {
                h.click("Play the sentence");
                h.settle(6000.0);
                h.click("Play slowly");
                h.settle(9000.0);
                typed(h, &right);
            }
            1 => {
                let end = right.char_indices().next_back().unwrap().0;
                h.type_into(FIELD, &format!("貓{}", &right[3..end]));
                h.click("Check");
            }
            2 => typed(h, &zhuyin(h)),
            3 => h.click("Show the sentence"),
            _ => {
                h.click("Show Zhuyin keys");
                h.wait(100.0);
                h.click_id("key-3105");
                h.click_id("key-back");
                h.click("Hide Zhuyin keys");
                h.type_into(FIELD, "qqq");
                h.click("Check");
                typed(h, &pinyin(h));
            }
        }
        h.wait(600.0);
        h.click("Play the sentence");
        h.settle(6000.0);
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        h.settle(6000.0);
        typed(h, &answer(h));
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_sentence_can_be_typed_in_characters_pinyin_and_zhuyin() {
    let h = Host::new();
    let env = h.env();
    let known = marking::readings(&env);
    assert_eq!(h.app().pack.len(), 78);
    for s in h.app().pack.values() {
        let want = marking::wants(&env, &s.t);
        assert_eq!(want.len(), bare(&s.t).chars().count(), "{}", s.id);
        let syl: Vec<&Syl> = want.iter().map(|w| w.syl.as_ref().unwrap()).collect();
        let join = |f: fn(&Syl) -> String, by: &str| syl.iter().map(|s| f(s)).collect::<Vec<_>>().join(by);
        let plain: String = join(Syl::pinyin_number, " ").chars().filter(|c| !c.is_ascii_digit()).collect();
        let ways = [
            text(&s.t),
            bare(&s.t),
            join(Syl::zhuyin, " "),
            join(Syl::pinyin, " "),
            join(Syl::pinyin, "'"),
            join(Syl::pinyin, " ").to_uppercase(),
            join(Syl::pinyin_number, " "),
            join(Syl::pinyin_number, ""),
            plain,
        ];
        for typed in ways {
            let m = marking::mark(&want, &marking::gots(&typed, &want), &known);
            assert!(m.len() == want.len() && m.iter().all(|m| m.kind == Kind::Right), "{}: {typed}: {:?}", s.id, Count::new(&m));
        }
        for i in 0..want.len() {
            let typed: String = want.iter().enumerate().map(|(k, w)| if k == i { '龜' } else { w.c }).collect();
            let m = marking::mark(&want, &marking::gots(&typed, &want), &known);
            let wrong: Vec<usize> = m.iter().enumerate().filter(|(_, m)| m.kind != Kind::Right).map(|(k, _)| k).collect();
            assert_eq!(wrong, [i], "{}: {typed}", s.id);
        }
    }
}

#[test]
fn a_wrong_tone_a_wrong_character_and_one_that_sounds_the_same_are_told_apart() {
    let h = Host::new();
    let kinds = |typed: &str| -> Vec<(char, Kind)> {
        marks(&h, "s005", typed).into_iter().filter(|m| m.1 != Kind::Right).map(|m| (m.0.unwrap_or('+'), m.1)).collect()
    };
    assert_eq!(kinds("媽媽早上再市場買菜"), [('在', Kind::Homophone)]);
    assert_eq!(kinds("媽媽早上在市場賣菜"), [('買', Kind::Tone)]);
    assert_eq!(kinds("媽媽早上在市場喝菜"), [('買', Kind::Character)]);
    assert_eq!(kinds("媽媽早上在市場買"), [('菜', Kind::Missing)]);
    assert_eq!(kinds("媽媽早上在市場買了菜"), [('+', Kind::Extra)]);
    assert_eq!(kinds("媽媽早上再市場賣喝"), [('在', Kind::Homophone), ('買', Kind::Tone), ('菜', Kind::Character)]);
    assert_eq!(kinds("ㄇㄚ ˙ㄇㄚ ㄗㄠˇㄕㄤˋㄗㄞˇㄕˋㄔㄤˇㄇㄞˇㄘㄞˋ"), [('在', Kind::Tone)]);
    assert_eq!(kinds("māma zǎoshàng zài shìchǎng mài cài"), [('買', Kind::Tone)]);
    assert_eq!(kinds("mama zaoshang zai shichang mai cai"), []);
    assert_eq!(kinds("mama zaoshang zai shichang mai"), [('菜', Kind::Missing)]);
}

#[test]
fn the_tone_that_is_heard_counts_as_right() {
    let h = Host::new();
    for typed in ["我會說ㄧ點中文", "我會說ㄧˋ點中文", "wǒ huì shuō yì diǎn zhōng wén", "wǒ huì shuō yī diǎn zhōng wén"]
    {
        assert!(all_right(&h, "s025", typed), "{typed}");
    }
    assert!(marks(&h, "s025", "我會說ㄧˇ點中文").contains(&(Some('一'), Kind::Tone)));
}

#[test]
fn other_ways_to_write_the_same() {
    let h = Host::new();
    assert!(all_right(&h, "s033", "桌子上有3本書"));
    assert!(all_right(&h, "s027", "我去過臺灣！"));
    assert!(all_right(&h, "s001", "wo3 今天 hěn máng"));
    let want = marking::wants(&h.env(), &h.app().pack["s001"].t);
    assert_eq!(marking::gots("ㄅㄆ", &want), [Got::Other("ㄅㄆ".into())]);
}

#[test]
fn a_right_answer_says_so_and_shows_the_sentence_and_its_meaning() {
    let mut h = only("s005");
    typed(&mut h, "媽媽早上在市場買菜");
    let r = h.last().clone();
    assert_eq!((r.correct, r.error_type, h.state()), (Some(true), None, "told"));
    assert!(h.text().contains("Right") && h.text().contains(&h.app().sentence().en));
    assert!(!h.has_id("yours"), "a right answer needs no second line");
}

#[test]
fn after_a_mistake_both_lines_stand_there_with_the_reason() {
    let mut h = only("s005");
    typed(&mut h, "媽媽早上再市場賣喝");
    let t = h.text();
    assert!(t.contains("6 of 9 characters right"), "{t}");
    assert!(t.contains("再") && t.contains("sounds the same"), "{t}");
    assert!(t.contains("mài") && t.contains("mǎi"), "{t}");
    assert_eq!(h.text_in("yours").matches(|c| "媽早上再市場賣喝".contains(c)).count(), 9);
    let r = h.last().clone();
    assert_eq!((r.correct, r.error_type), (Some(false), Some(ErrorType::Syllable)));
    assert_eq!(r.detail.as_ref().unwrap()["missed"], json!(["在", "買", "菜"]));
}

#[test]
fn a_character_that_only_sounds_the_same_counts_as_heard() {
    let mut h = only("s005");
    typed(&mut h, "媽媽早上再市場買菜");
    assert!(h.text().contains("You heard it right"), "{}", h.text());
    assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Form)));
    assert_eq!(h.app().run.told(), Some(Mark::Half));
}

#[test]
fn pinyin_without_tones_is_right_and_says_that_the_tones_were_not_checked() {
    let mut h = only("s005");
    typed(&mut h, "mama zaoshang zai shichang mai cai");
    assert_eq!(h.last().correct, Some(true));
    assert!(h.text().contains("You typed no tones"), "{}", h.text());
    let mut h = only("s005");
    typed(&mut h, "māma zǎoshàng zài shìchǎng mǎi cài");
    assert_eq!(h.last().correct, Some(true));
    assert!(!h.text().contains("You typed no tones"), "{}", h.text());
}

#[test]
fn letters_that_are_no_sound_are_not_counted() {
    let mut h = only("s005");
    typed(&mut h, "qqq");
    assert_eq!((h.results().len(), h.state() == "told"), (0, false));
    assert!(h.text().contains("Nothing has been counted"), "{}", h.text());
    typed(&mut h, "媽媽早上在市場買菜");
    assert_eq!(h.last().correct, Some(true));
}

#[test]
fn it_can_be_played_as_often_as_wanted_and_the_plays_are_noted() {
    let mut h = Host::new();
    h.click("Start");
    assert_eq!(h.state(), "playing");
    h.settle(6000.0);
    assert_eq!(h.state(), "typing");
    for _ in 0..4 {
        h.click("Play the sentence");
    }
    h.click("Play slowly");
    assert_eq!(h.played.len(), 6);
    typed(&mut h, "貓");
    assert_eq!(replays(&h), json!(5));
    h.click_id("next");
    typed(&mut h, "貓");
    assert_eq!(replays(&h), json!(0));
}

#[test]
fn the_zhuyin_keys_on_the_screen_are_enough() {
    for width in [360.0, 1000.0] {
        let mut h = Host::new();
        h.engine.width = width;
        h.click("Start");
        h.click("Show Zhuyin keys");
        for s in syllables(&h) {
            let (letters, tone) = s.zhuyin_parts();
            for c in letters.chars().chain([tone.unwrap_or(' ')]) {
                let id = if c == ' ' { "key-first".to_string() } else { format!("key-{:x}", c as u32) };
                if !h.has_id(&id) {
                    h.click_id("key-page");
                }
                h.click_id(&id);
            }
        }
        h.click("Check");
        assert_eq!(h.last().correct, Some(true));
    }
}

#[test]
fn nothing_of_the_sentence_is_shown_before_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..h.app().run.ids.len() {
        let t = h.all_text();
        assert!(h.app().sentence().words().iter().all(|w| !t.contains(&w.w)), "{t}");
        assert!(!t.contains(&h.app().sentence().en));
        typed(&mut h, "貓");
        h.click_id("next");
    }
}

#[test]
fn a_reload_keeps_the_answer_and_the_plays() {
    let mut h = Host::new();
    h.click("Start");
    h.click("Play the sentence");
    h.click("Show Zhuyin keys");
    h.click_id("key-3105");
    let id = h.app().run.id().to_string();
    h.reload();
    assert_eq!((h.app().run.id(), h.state(), h.app().typed.text.as_str()), (id.as_str(), "typing", "ㄅ"));
    h.click_id("key-311a");
    h.click_id("key-2cb");
    assert_eq!(h.app().typed.text.trim(), "ㄅㄚˋ");
    h.click("Check");
    assert_eq!(replays(&h), json!(1));
    let before = h.text_in("told");
    h.reload();
    assert_eq!((h.state(), h.text_in("told")), ("told", before));
}

#[test]
fn sentences_that_went_badly_come_back() {
    let mut h = Host::new();
    h.click("Start");
    let ids = h.app().run.ids.clone();
    for n in 0..ids.len() {
        let right = answer(&h);
        typed(&mut h, if n == 1 { "貓" } else { &right });
        h.click_id("next");
    }
    h.click("Practice again");
    let next = &h.app().run.ids;
    assert!(next.contains(&ids[1]));
    assert!(ids.iter().enumerate().all(|(n, id)| n == 1 || !next.contains(id)), "the others are new");
}
