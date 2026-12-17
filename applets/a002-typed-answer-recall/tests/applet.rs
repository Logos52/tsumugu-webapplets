use a002_typed_answer_recall::answer::*;
use a002_typed_answer_recall::*;
use ts_kit::host::{TestHost, all, shared_checks, text_of};
use ts_kit::lang::compare::gloss_match;
use ts_kit::lang::syllable::{Script, join_pinyin};
use ts_kit::prelude::*;

type Host = TestHost<App>;
const SOUND: &str = "How does it sound?";
const MEANING: &str = "What does it mean in English?";

fn word(h: &Host) -> Word {
    h.app().word(&h.env()).cloned().unwrap()
}
fn numbers(s: &[Syl]) -> String {
    s.iter().map(Syl::pinyin_number).collect()
}
/// Another tone on the first syllable that has one.
fn other_tone(s: &[Syl]) -> Vec<Syl> {
    let mut s = s.to_vec();
    let i = s.iter().position(|s| s.tone != 5).unwrap();
    s[i].tone = if s[i].tone == 4 { 1 } else { 4 };
    s
}
/// One word, which is read mǎ.
fn horse() -> Host {
    Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "ma", "hanzi": "馬", "zhuyin": "ㄇㄚˇ", "gloss": "horse" }
    ]}}))
}
/// The pieces on the screen that are marked as wrong.
fn marked(h: &Host) -> Vec<String> {
    all(&h.view()).iter().filter(|(_, e)| e.class == "bad").map(|(_, e)| e.kids.iter().map(text_of).collect()).collect()
}

/// Types the sound of every word: right, with a wrong tone, with a wrong syllable, with the
/// keys on the screen, unreadable, and not at all.
fn play(h: &mut Host) {
    h.click("The meaning");
    h.click("The sound");
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let w = word(h);
        match n {
            1 => h.type_into(SOUND, &numbers(&other_tone(&w.syl))),
            2 => {
                h.type_into(SOUND, "hello");
                h.key("Enter");
                h.type_into(SOUND, &w.zy);
            }
            3 => h.type_into(SOUND, "ma3 lu4"),
            4 => {
                h.click("Show zhuyin keys");
                // These keys have the same place on a wide and on a narrow screen.
                h.wait(100.0);
                h.click("ㄅ");
                h.wait(100.0);
                h.click("Delete");
                h.click("Hide zhuyin keys");
                h.wait(100.0);
                h.type_into(SOUND, &format!("{} ma1", numbers(&w.syl)));
            }
            5 => {
                h.click("Show the answer");
                h.wait(1500.0);
                h.click("Play the word");
                h.wait(1500.0);
                h.click("Next");
                continue;
            }
            _ => h.type_into(SOUND, &numbers(&w.syl)),
        }
        h.key("Enter");
        h.wait(1500.0);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn play_meanings() {
    let mut h = Host::new();
    h.click("The meaning");
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let w = word(&h);
        if n == 0 {
            h.click("Play the word");
            h.wait(1500.0);
        }
        match n {
            1 => h.type_into(MEANING, "a green elephant"),
            2 => {
                let m = meanings(&w.en).remove(0);
                h.type_into(MEANING, &format!("{m} elephant"));
            }
            _ => h.type_into(MEANING, &meanings(&w.en).remove(0)),
        }
        h.click("Check");
        assert_eq!(h.state(), if matches!(n, 1 | 2) { "wrong" } else { "correct" }, "{}", w.en);
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
    h.keep("play-meaning");
}

#[test]
fn tone_number_tone_mark_and_zhuyin_are_all_accepted() {
    for typed in ["ma3", "mǎ", "ㄇㄚˇ", "MA3", " ma3 "] {
        let mut h = horse();
        h.click("Start");
        h.type_into(SOUND, typed);
        h.click("Check");
        assert_eq!(h.state(), "correct", "{typed}");
        assert_eq!(h.last().correct, Some(true));
    }
    // With the keys on the screen. A narrow screen turns to the finals by itself.
    for width in [390.0, 720.0] {
        let mut h = horse();
        h.engine.width = width;
        h.click("Start");
        h.click("Show zhuyin keys");
        h.click("ㄇ");
        h.click("ㄚ");
        h.click("ˇ third tone");
        h.click("Check");
        assert_eq!(h.state(), "correct");
    }
    // And for every word of the list.
    for w in &h_words() {
        let spaced: Vec<String> = w.syl.iter().map(Syl::pinyin_number).collect();
        for typed in [numbers(&w.syl), spaced.join(" "), join_pinyin(&w.syl), w.py.clone(), w.zy.clone(), w.zy.replace(' ', "")] {
            assert_eq!(judge(Ask::Sound, w, &typed), Outcome::Right, "{} typed as {typed}", w.w);
        }
    }
}

fn h_words() -> Vec<Word> {
    Host::new().env().words.clone()
}

#[test]
fn a_wrong_tone_is_logged_apart_from_a_wrong_syllable() {
    for (typed, error, says) in [
        ("ma4", ErrorType::Tone, "wrong tone"),
        ("na3", ErrorType::Syllable, "Wrong syllable"),
        ("na4", ErrorType::Syllable, "Wrong syllable"),
    ] {
        let mut h = horse();
        h.click("Start");
        h.type_into(SOUND, typed);
        h.click("Check");
        assert_eq!((h.state(), h.last().error_type), ("wrong", Some(error)), "{typed}");
        assert!(h.text().contains(says), "{}", h.text());
        h.key("Enter");
        let end = h.text();
        let count = |label: &str| h.completes()[0][label].clone();
        assert_eq!(count("toneErrors"), u32::from(error == ErrorType::Tone), "{end}");
        assert_eq!(count("syllableErrors"), u32::from(error == ErrorType::Syllable));
    }
    for w in &h_words() {
        assert_eq!(judge(Ask::Sound, w, &numbers(&other_tone(&w.syl))), Outcome::Wrong(ErrorType::Tone), "{}", w.w);
        let mut s = w.syl.clone();
        s[0].base = if s[0].base == "lu" { "ma" } else { "lu" }.into();
        assert_eq!(judge(Ask::Sound, w, &numbers(&s)), Outcome::Wrong(ErrorType::Syllable), "{}", w.w);
    }
}

#[test]
fn only_the_wrong_part_is_marked() {
    for (typed, bad) in [
        ("ma4", vec!["à"]),
        ("mà", vec!["à"]),
        ("ㄇㄚˋ", vec!["ˋ"]),
        ("ㄇㄚ", vec!["ˉ"]),
        ("na3", vec!["n"]),
        ("ㄋㄚˇ", vec!["ㄋ"]),
        ("mai3", vec!["ǎ", "i"]),
    ] {
        let mut h = horse();
        h.click("Start");
        h.type_into(SOUND, typed);
        h.click("Check");
        assert_eq!(marked(&h), bad, "{typed}");
    }
    // For every word and each of its syllables: a change in one syllable marks nothing else,
    // and a change of tone marks one piece.
    for w in &h_words() {
        for i in 0..w.syl.len() {
            for script in [Script::Pinyin, Script::Zhuyin] {
                let mut got = w.syl.clone();
                got[i].tone = got[i].tone % 4 + 1;
                let parts = sound_parts(&w.syl, script, &got);
                assert_eq!(parts.len(), w.syl.len(), "{}", w.w);
                for (k, p) in parts.iter().enumerate() {
                    let bad = p.pieces.iter().filter(|(_, p)| *p != Part::Good).count();
                    assert_eq!(bad, usize::from(k == i), "{} syllable {k} as {:?}", w.w, p.pieces);
                }
            }
        }
        assert!(sound_parts(&w.syl, Script::Pinyin, &w.syl).iter().all(|p| p.pieces.iter().all(|p| p.1 == Part::Good)));
    }
}

#[test]
fn only_the_wrong_word_of_a_meaning_is_marked() {
    let bad = |gloss: &str, typed: &str| -> Vec<(String, Part)> {
        meaning_parts(gloss, typed).into_iter().flat_map(|s| s.pieces).filter(|p| p.1 != Part::Good).collect()
    };
    assert_eq!(bad("older brother", "older sister"), [("sister".into(), Part::Bad)]);
    assert_eq!(bad("older brother", "brother"), [("older".into(), Part::Missing)]);
    assert_eq!(bad("to buy", "to sell"), [("to".into(), Part::Bad), ("sell".into(), Part::Bad)]);
    assert_eq!(bad("table; desk", "desk, chair"), [("chair".into(), Part::Bad)]);
    assert_eq!(bad("traffic light", "trafic light"), []);
}

#[test]
fn every_part_of_a_gloss_is_accepted() {
    for w in &h_words() {
        let all = meanings(&w.en);
        assert!(!all.is_empty(), "{}", w.en);
        for m in all {
            assert!(gloss_match(&m, &w.en) && judge(Ask::Meaning, w, &m) == Outcome::Right, "{m} for {}", w.en);
        }
    }
}

#[test]
fn the_answer_is_not_on_the_screen_before_the_check() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..h.app().run.ids.len() {
        let w = word(&h);
        let t = h.text();
        assert!(t.contains(&w.en) && !t.contains(&w.zy) && !t.contains(&w.py), "{t}");
        assert!(!h.controls().iter().any(|c| c == "Play the word"));
        h.click("Show the answer");
        assert!(h.text().contains(&w.zy));
        assert_eq!((h.last().correct, h.last().hints_used), (Some(false), Some(1)));
        h.key("Enter");
    }
    h.click("The meaning");
    h.key("Enter");
    for _ in 0..h.app().run.ids.len() {
        let w = word(&h);
        assert!(!h.all_text().contains(&w.en), "{}", h.text());
        h.type_into(MEANING, "nothing");
        h.key("Enter");
        assert!(h.text().contains(&w.en));
        h.key("Enter");
    }
}

#[test]
fn text_that_cannot_be_read_is_not_scored() {
    let mut h = horse();
    h.click("Start");
    for (typed, says) in [("hello", "not pinyin"), ("馬", "not pinyin"), ("ma", "Add the tones")] {
        h.type_into(SOUND, typed);
        h.key("Enter");
        assert_eq!((h.state(), h.results().len()), ("typing", 0));
        assert!(h.text().contains(says), "{}", h.text());
    }
    h.type_into(SOUND, "ma3");
    assert!(!h.text().contains("Add the tones"));
    h.key("Enter");
    assert_eq!((h.state(), h.results().len()), ("correct", 1));
}

#[test]
fn tones_as_spoken_are_right() {
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "1", "hanzi": "你好", "zhuyin": "ㄋㄧˇ ㄏㄠˇ", "gloss": "hello" }
    ]}}));
    h.click("Start");
    h.type_into(SOUND, "ni2 hao3");
    h.key("Enter");
    assert_eq!(h.state(), "correct");
    assert!(h.text().contains("change in speech"));
}

#[test]
fn a_reload_keeps_the_typed_text() {
    let mut h = Host::new();
    h.click("Start");
    h.type_into(SOUND, "zhong1");
    let (id, text) = (h.app().run.id().to_string(), h.text());
    h.reload();
    assert_eq!((h.state(), h.app().run.id(), h.text()), ("typing", id.as_str(), text.clone()));
    h.click("Check");
    let told = h.text();
    h.reload();
    assert_eq!(h.text(), told);
}
