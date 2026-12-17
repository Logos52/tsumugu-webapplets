use a028_sentence_dictation::marking::{self, Count, Got, Kind};
use a028_sentence_dictation::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::{bare, text};
use ts_kit::prelude::*;

type Host = TestHost<App>;
const FIELD: &str = "Your sentence";

fn answer(h: &Host) -> String {
    bare(&h.app().sentence().t)
}
fn zhuyin(h: &Host) -> String {
    let want = marking::wants(&h.env(), &h.app().sentence().t);
    want.iter().map(|w| w.syl.as_ref().unwrap().zhuyin()).collect::<Vec<_>>().join(" ")
}
/// Marks an answer to one sentence of the pack.
fn marks(h: &Host, id: &str, typed: &str) -> Vec<(Option<char>, Kind)> {
    let s = h.app().pack().iter().find(|s| s.id == id).unwrap();
    let m = marking::mark(&marking::wants(&h.env(), &s.t), &marking::gots(typed), &marking::readings(&h.env()));
    m.into_iter().map(|m| (m.want.map(|w| w.c), m.kind)).collect()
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
                h.type_into(FIELD, &right);
                h.wait(100.0);
                h.key("Enter");
            }
            1 => {
                // The last character is left out, and the first one is wrong.
                let end = right.char_indices().next_back().unwrap().0;
                h.type_into(FIELD, &format!("貓{}", &right[3..end]));
                h.click("Check");
            }
            2 => {
                h.type_into(FIELD, &zhuyin(h));
                h.click("Check");
            }
            3 => {
                let wrong = zhuyin(h).replacen('ˋ', "ˇ", 1);
                h.type_into(FIELD, &wrong);
                h.click("Check");
            }
            _ => {
                // On the keys of the screen, which are at the same place at every width.
                h.click("Show zhuyin keys");
                h.wait(100.0);
                h.click_id("key-3105");
                h.click_id("key-back");
                h.click("Hide zhuyin keys");
                h.type_into(FIELD, &text(&h.app().sentence().t.clone()));
                h.wait(100.0);
                h.key("Enter");
            }
        }
        h.wait(600.0);
        h.click("Play the sentence");
        h.settle(6000.0);
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// For every sentence of the pack: the right answer in characters and in zhuyin has every
/// character marked right, and one changed character is the only one marked wrong.
#[test]
fn the_diff_marks_each_character_right_or_wrong() {
    let h = Host::new();
    let env = h.env();
    let known = marking::readings(&env);
    assert!(h.app().pack().len() >= 70);
    for s in h.app().pack() {
        let want = marking::wants(&env, &s.t);
        assert_eq!(want.len(), bare(&s.t).chars().count(), "{}", s.id);
        assert!(want.iter().all(|w| w.syl.is_some()), "{} has a character without a reading", s.id);
        let zy = want.iter().map(|w| w.syl.as_ref().unwrap().zhuyin()).collect::<Vec<_>>().join(" ");
        for typed in [text(&s.t), bare(&s.t), zy] {
            let m = marking::mark(&want, &marking::gots(&typed), &known);
            assert!(m.len() == want.len() && m.iter().all(|m| m.kind == Kind::Right), "{}: {typed}", s.id);
        }
        for i in 0..want.len() {
            let typed: String = want.iter().enumerate().map(|(k, w)| if k == i { '龜' } else { w.c }).collect();
            let m = marking::mark(&want, &marking::gots(&typed), &known);
            let wrong: Vec<usize> = m.iter().enumerate().filter(|(_, m)| m.kind != Kind::Right).map(|(k, _)| k).collect();
            assert_eq!(wrong, [i], "{}: {typed}", s.id);
        }
    }
}

#[test]
fn the_screen_shows_each_character_with_its_mark() {
    let mut h = Host::new();
    h.click("Start");
    let right = answer(&h);
    let first = right.chars().next().unwrap();
    h.type_into(FIELD, &right.replacen(first, "貓", 1));
    h.click("Check");
    assert_eq!(h.state(), "diff-shown");
    let cells = h.text_in("cells").split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(cells.contains(&format!("{first} wrong, character You wrote 貓")), "{cells}");
    for c in right.chars().skip(1) {
        assert!(cells.contains(&format!("{c} right")), "{c}: {cells}");
    }
    let n = right.chars().count();
    assert!(h.text().contains(&format!("{} of {n} characters right", n - 1)));
    assert!(h.text().contains(&h.app().sentence().en), "the meaning comes with the result");
}

#[test]
fn tone_character_and_homophone_errors_are_counted_apart() {
    let h = Host::new();
    // s005 is 媽媽早上在市場買菜。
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

    let s = h.app().pack().iter().find(|s| s.id == "s005").unwrap().clone();
    let m = marking::mark(&marking::wants(&h.env(), &s.t), &marking::gots("媽媽早上再市場賣"), &marking::readings(&h.env()));
    assert_eq!(Count::new(&m), Count { of: 9, right: 6, characters: 1, tones: 1, homophones: 1 });
}

/// The three counts are on the screen, in the result and in the summary of the round.
#[test]
fn the_counts_are_shown_and_sent() {
    let pack = std::fs::read_to_string(ts_kit::host::root().join("packs/sentences.json")).unwrap();
    let mut pack: Value = serde_json::from_str(&pack).unwrap();
    pack["sentences"].as_array_mut().unwrap().retain(|s| s["id"] == "s005");
    let mut h = Host::with_pack("sentences", Some(&pack.to_string()));
    h.click("Start");
    h.type_into(FIELD, "媽媽早上再市場賣喝");
    h.click("Check");
    let t = h.text();
    let count = |name: &str| t.lines().skip_while(|l| !l.contains(name)).nth(1).map(str::to_string);
    for name in ["wrong characters", "wrong tones", "wrong homophones"] {
        assert_eq!(count(name).as_deref(), Some("1"), "{name}: {t}");
    }
    assert!(t.contains("再 sounds the same"), "{t}");
    assert!(t.contains("買 is ㄇㄞˇ. You wrote 賣, ㄇㄞˋ."), "{t}");
    let r = h.last().clone();
    let d = r.detail.as_ref().unwrap();
    assert_eq!((&d["characterErrors"], &d["toneErrors"], &d["homophoneErrors"]), (&json!(1), &json!(1), &json!(1)));
    assert_eq!((r.correct, r.error_type), (Some(false), Some(ErrorType::Syllable)));
    assert_eq!(d["missed"], json!(["在", "買", "菜"]));
    h.click_id("next");
    let c = &h.completes()[0];
    assert_eq!((&c["characterErrors"], &c["toneErrors"], &c["homophoneErrors"]), (&json!(1), &json!(1), &json!(1)));
}

#[test]
fn replay_is_allowed_and_logged() {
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
    assert!(h.text().contains("Played again 5 times."));
    let right = answer(&h);
    h.type_into(FIELD, &right);
    h.click("Check");
    assert_eq!(h.last().detail.as_ref().unwrap()["replays"], 5);
    h.click_id("next");
    let right = answer(&h);
    h.type_into(FIELD, &right);
    h.click("Check");
    assert_eq!(h.last().detail.as_ref().unwrap()["replays"], 0, "the count starts again with every sentence");
    for _ in 2..h.app().run.ids.len() {
        h.click_id("next");
        h.type_into(FIELD, "貓");
        h.click("Check");
    }
    h.click_id("next");
    assert_eq!(h.completes()[0]["replays"], 5);
}

/// 我會說一點中文: 一 is written ㄧ in the dictionary and spoken ㄧˋ here.
#[test]
fn the_tone_that_is_heard_counts_as_right() {
    let h = Host::new();
    for typed in ["我會說ㄧ點中文", "我會說ㄧˋ點中文"] {
        assert!(marks(&h, "s025", typed).iter().all(|m| m.1 == Kind::Right), "{typed}");
    }
    assert!(marks(&h, "s025", "我會說ㄧˇ點中文").contains(&(Some('一'), Kind::Tone)));
}

#[test]
fn other_ways_to_write_the_same() {
    let h = Host::new();
    assert!(marks(&h, "s033", "桌子上有3本書").iter().all(|m| m.1 == Kind::Right));
    assert!(marks(&h, "s027", "我去過臺灣！").iter().all(|m| m.1 == Kind::Right));
    assert!(marks(&h, "s001", "wo3 今天 hěn máng").iter().all(|m| m.1 == Kind::Right));
    assert_eq!(marking::gots("ㄅㄆ"), [Got::Other("ㄅㄆ".into())], "letters that are no syllable stay as they are");
}

/// Every sentence can be typed with the keys on the screen.
#[test]
fn the_zhuyin_keys_on_the_screen_are_enough() {
    for width in [360.0, 1000.0] {
        let mut h = Host::new();
        h.engine.width = width;
        h.click("Start");
        h.click("Show zhuyin keys");
        for w in marking::wants(&h.env(), &h.app().sentence().t) {
            let (letters, tone) = w.syl.unwrap().zhuyin_parts();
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
        assert_eq!(h.last().detail.as_ref().unwrap()["mode"], "zhuyin");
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
        h.type_into(FIELD, "貓");
        h.click("Check");
        h.click_id("next");
    }
}

#[test]
fn a_reload_keeps_the_answer_and_the_replays() {
    let mut h = Host::new();
    h.click("Start");
    h.click("Play the sentence");
    h.click("Show zhuyin keys");
    h.click_id("key-3105");
    let id = h.app().run.id().to_string();
    h.reload();
    assert_eq!((h.app().run.id(), h.state(), h.app().typed.text.as_str()), (id.as_str(), "typing", "ㄅ"));
    // The next letter joins the one before the reload.
    h.click_id("key-311a");
    h.click_id("key-2cb");
    assert_eq!(h.app().typed.text.trim(), "ㄅㄚˋ");
    h.click("Check");
    assert_eq!(h.last().detail.as_ref().unwrap()["replays"], 1);
    let before = h.text_in("cells");
    h.reload();
    assert_eq!((h.state(), h.text_in("cells")), ("diff-shown", before));
}

#[test]
fn sentences_that_went_badly_come_back() {
    let mut h = Host::new();
    h.click("Start");
    let ids = h.app().run.ids.clone();
    for n in 0..ids.len() {
        let right = answer(&h);
        h.type_into(FIELD, if n == 1 { "貓" } else { &right });
        h.click("Check");
        h.click_id("next");
    }
    h.click("Practise again");
    let next = &h.app().run.ids;
    assert!(next.contains(&ids[1]));
    assert!(ids.iter().enumerate().all(|(n, id)| n == 1 || !next.contains(id)), "the others are new");
}
