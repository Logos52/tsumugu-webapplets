use a002_typed_answer_recall::answer::*;
use a002_typed_answer_recall::*;
use std::collections::BTreeSet;
use ts_kit::host::{TestHost, all, recorded, shared_checks, text_of, unrecorded};
use ts_kit::lang::compare::{Edit, compare, diff_words, gloss_match};
use ts_kit::lang::syllable::{join_pinyin, parse_pinyin};
use ts_kit::prelude::*;

type Host = TestHost<App>;
const SOUND: &str = "How does it sound?";
const MEANING: &str = "What does it mean in English?";

fn word(h: &Host) -> Word {
    h.app().word(&h.env()).cloned().unwrap()
}
fn pack() -> Vec<Word> {
    Host::with(json!({ "options": { "lesson": 0 } })).env().words.clone()
}
fn numbers(s: &[Syl]) -> String {
    s.iter().map(Syl::pinyin_number).collect()
}
fn syllables(s: &str) -> Vec<Syl> {
    parse_pinyin(s).unwrap()
}
fn other_tone(w: &Word) -> String {
    numbers(&tone::others(w)[0])
}
fn list(words: &[(&str, &str, &str)]) -> Value {
    let items: Vec<Value> =
        words.iter().map(|(w, zy, en)| json!({ "id": w, "hanzi": w, "zhuyin": zy, "gloss": en, "tags": ["level-1"] })).collect();
    json!({ "vocab": { "version": 1, "source": "student", "items": items } })
}
fn horse() -> Value {
    list(&[("馬", "ㄇㄚˇ", "horse")])
}
fn asked(config: Value, typed: &str) -> Host {
    let mut h = Host::with(config);
    h.click("Start");
    h.type_into(SOUND, typed);
    h.key("Enter");
    h
}
fn with_class(h: &Host, class: &str) -> Vec<String> {
    all(&h.view()).iter().filter(|(_, e)| e.class == class).map(|(_, e)| e.kids.iter().map(text_of).collect()).collect()
}
fn texts<M>(e: &El<M>) -> String {
    e.kids.iter().map(|k| if let Node::Text(t) = k { t.to_string() } else { k.el().map(texts).unwrap_or_default() }).collect()
}
fn page(h: &Host) -> String {
    let tree = h.view();
    let attrs: Vec<String> = all(&tree).iter().flat_map(|(_, e)| e.attrs.iter().map(|(_, v)| v.to_string())).collect();
    attrs.join("\n") + "\n" + &h.all_text()
}
fn beside(h: &Host) -> Vec<String> {
    all(&h.view()).iter().filter(|(_, e)| e.class.starts_with('r') && e.class.ends_with("in")).map(|(_, e)| texts(e)).collect()
}

fn press_keys(h: &mut Host, w: &Word) {
    for s in &w.syl {
        let (letters, tone) = s.zhuyin_parts();
        for c in letters.chars() {
            h.click(&c.to_string());
        }
        h.click(match tone {
            None => "first tone",
            Some('ˊ') => "ˊ second tone",
            Some('ˇ') => "ˇ third tone",
            Some('ˋ') => "ˋ fourth tone",
            _ => "˙ neutral tone",
        });
    }
}

fn play(h: &mut Host) {
    h.click("The meaning");
    h.click("The sound");
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let w = word(h);
        match n {
            1 => h.type_into(SOUND, &other_tone(&w)),
            2 => {
                h.type_into(SOUND, "hello");
                h.key("Enter");
                h.type_into(SOUND, &w.zy);
            }
            3 => h.type_into(SOUND, "ma3 lu4"),
            4 => {
                h.click("Show Zhuyin keys");
                h.click("ㄅ");
                h.click("Delete");
                h.click("Hide Zhuyin keys");
                h.type_into(SOUND, &numbers(&w.syl));
            }
            5 => {
                h.click("Show the answer");
                h.wait(1500.0);
                h.click("Play the word");
                h.wait(1000.0);
                h.tap_word(&w.w);
                h.key("Escape");
                h.click("Next");
                continue;
            }
            _ => h.type_into(SOUND, &numbers(&w.syl)),
        }
        h.key("Enter");
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn play_meaning() {
    let mut h = Host::new();
    h.click("The meaning");
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let w = word(&h);
        let first = meanings(&w.en).remove(0);
        match n {
            0 => {
                h.click("Play the word");
                h.wait(1000.0);
                h.type_into(MEANING, &first);
            }
            1 => h.type_into(MEANING, "a green elephant"),
            2 => h.type_into(MEANING, &format!("{first}, elephant")),
            3 => {
                h.click("Show the answer");
                h.key("Enter");
                continue;
            }
            _ => h.type_into(MEANING, &first),
        }
        h.click("Check");
        assert_eq!(h.state(), if matches!(n, 1 | 2) { "wrong" } else { "correct" }, "{}", w.en);
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
    h.keep("play-meaning");
}

#[test]
fn tone_numbers_tone_marks_and_zhuyin_are_all_accepted() {
    for typed in ["ma3", "mǎ", "ㄇㄚˇ", "MA3", " ma3 "] {
        let h = asked(horse(), typed);
        assert_eq!((h.state(), h.last().correct), ("correct", Some(true)), "{typed}");
    }
    for width in [390.0, 720.0] {
        let mut h = Host::with(horse());
        h.engine.width = width;
        h.click("Start");
        h.click("Show Zhuyin keys");
        let w = word(&h);
        press_keys(&mut h, &w);
        h.click("Check");
        assert_eq!(h.state(), "correct");
    }
    for w in &pack() {
        let spaced: Vec<String> = w.syl.iter().map(Syl::pinyin_number).collect();
        for typed in [numbers(&w.syl), spaced.join(" "), join_pinyin(&w.syl), w.py.clone(), w.zy.clone(), w.zy.replace(' ', "")] {
            assert_eq!(judge(Ask::Sound, w, &typed), Outcome::Right, "{} typed as {typed}", w.w);
        }
    }
}

#[test]
fn a_wrong_tone_is_logged_as_a_tone_error_and_not_as_a_syllable_error() {
    for (typed, error, says) in [
        ("ma4", ErrorType::Tone, "Right syllable, wrong tone"),
        ("na3", ErrorType::Syllable, "Wrong syllable"),
        ("na4", ErrorType::Syllable, "Wrong syllable"),
        ("ma3 lu4", ErrorType::Syllable, "Too many syllables"),
    ] {
        let h = asked(horse(), typed);
        assert_eq!((h.state(), h.last().correct, h.last().error_type), ("wrong", Some(false), Some(error)), "{typed}");
        assert!(h.shows(says), "{}", h.text());
    }
    for (typed, error, says) in [
        ("ma3 lu3", ErrorType::Tone, "Right syllables, wrong tone\n"),
        ("ma4 lu3", ErrorType::Tone, "Right syllables, wrong tones\n"),
        ("ma3", ErrorType::Syllable, "Too few syllables\n"),
        ("ma4 nu4", ErrorType::Syllable, "Wrong syllable\n"),
        ("na3 nu4", ErrorType::Syllable, "Wrong syllables\n"),
    ] {
        let h = asked(list(&[("馬路", "ㄇㄚˇ ㄌㄨˋ", "road")]), typed);
        assert_eq!(h.last().error_type, Some(error), "{typed}");
        assert!(h.text().contains(says), "{}", h.text());
    }
    let mut tones = 0;
    for w in &pack() {
        for wrong in tone::others(w) {
            assert_eq!(judge(Ask::Sound, w, &numbers(&wrong)), Outcome::Wrong(ErrorType::Tone), "{} as {}", w.w, numbers(&wrong));
            tones += 1;
        }
        let mut s = w.syl.clone();
        s[0].base = if s[0].base == "lu" { "ma" } else { "lu" }.into();
        assert_eq!(judge(Ask::Sound, w, &numbers(&s)), Outcome::Wrong(ErrorType::Syllable), "{}", w.w);
    }
    assert!(tones > 2000, "{tones}");
}

#[test]
fn the_result_counts_wrong_tones_and_wrong_syllables_apart() {
    let mut h = Host::new();
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let w = word(&h);
        match n {
            0 | 1 => h.type_into(SOUND, &other_tone(&w)),
            2..=4 => h.type_into(SOUND, &format!("{} lü4", numbers(&w.syl))),
            5 => h.click("Show the answer"),
            _ => h.type_into(SOUND, &numbers(&w.syl)),
        }
        h.key("Enter");
        if n != 5 {
            h.key("Enter");
        }
    }
    assert_eq!(h.state(), "done");
    let sum = &h.completes()[0];
    assert_eq!(
        (&sum["toneErrors"], &sum["syllableErrors"], &sum["right"], &sum["mode"]),
        (&json!(2), &json!(3), &json!(2), &json!("sound"))
    );
    assert!(h.shows("6 to look at again"), "{}", h.text());
}

#[test]
fn only_the_wrong_part_of_a_reading_is_marked() {
    for (typed, bad) in [
        ("ma4", vec!["à"]),
        ("mà", vec!["à"]),
        ("ㄇㄚˋ", vec!["ˋ"]),
        ("ㄇㄚ", vec!["ˉ"]),
        ("na3", vec!["n"]),
        ("ㄋㄚˇ", vec!["ㄋ"]),
        ("mai3", vec!["ǎ", "i"]),
        ("ma3", vec![]),
    ] {
        let h = asked(horse(), typed);
        assert_eq!(with_class(&h, "bad"), bad, "{typed}");
    }
    let mut tested = 0;
    for w in &pack() {
        for (i, own) in w.syl.iter().enumerate() {
            let tone = Syl { tone: own.tone % 4 + 1, ..own.clone() };
            let rest = &own.base[own.initial().len()..];
            let first = ["b", "d", "g", "zh", "s", "j", "l"].iter().filter_map(|c| Syl::new(&format!("{c}{rest}"), own.tone));
            let first = first.filter(|s| s.initial() != own.initial() && s.final_() == own.final_()).take(1);
            for typed in first.chain([tone]) {
                let mut all_typed = w.syl.clone();
                all_typed[i] = typed.clone();
                for zhuyin in [false, true] {
                    let line: Node<Msg> = diff::syllables(&compare(&w.syl, &all_typed), zhuyin);
                    let marked = line.el().unwrap().kids.iter().map(|k| {
                        let bad: Vec<String> = all(k).iter().filter(|(_, e)| e.class == "bad").map(|(_, e)| texts(e)).collect();
                        bad.concat()
                    });
                    let wrong = match (typed.tone == own.tone, zhuyin) {
                        (true, false) => typed.initial().to_string(),
                        (true, true) => typed.zhuyin().trim_start_matches('˙').chars().take(1).collect(),
                        (false, false) => typed.pinyin().chars().filter(|c| !c.is_ascii() && *c != 'ü').collect(),
                        (false, true) => typed.zhuyin_parts().1.map_or("ˉ".into(), String::from),
                    };
                    let expected: Vec<String> = (0..w.syl.len()).map(|k| if k == i { wrong.clone() } else { String::new() }).collect();
                    assert_eq!(marked.collect::<Vec<_>>(), expected, "{} typed as {}", w.w, numbers(&all_typed));
                    tested += 1;
                }
            }
        }
    }
    assert!(tested > 1500, "{tested}");
}

#[test]
fn only_the_wrong_word_of_a_meaning_is_marked() {
    let line = |gloss: &str, typed: &str| {
        let (want, got) = correction(gloss, typed);
        let edits = diff_words(&want, &got);
        let show = |e: &Edit<String>| match e {
            Edit::Same(w) => w.clone(),
            Edit::Wrong { want, got } => format!("[{want}|{got}]"),
            Edit::Missing(w) => format!("[{w}|]"),
            Edit::Extra(w) => format!("[|{w}]"),
        };
        edits.iter().map(show).collect::<Vec<_>>().join(" ")
    };
    for (gloss, typed, shown) in [
        ("older brother", "older sister", "older [brother|sister]"),
        ("older brother", "brother", "[older|] brother"),
        ("older brother", "an older sister, aunt", "older [brother|sister] [|aunt]"),
        ("to buy", "to sell", "to [buy|sell]"),
        ("to buy", "sell", "to [buy|sell]"),
        ("to buy", "buy", "to buy"),
        ("to take in the hand", "take in hand", "to take in the hand"),
        ("to finish work for the day", "finish work", "to finish work [for|] the [day|]"),
        ("table; desk", "desk, chair", "desk [|chair]"),
        ("table; desk", "chair", "[table|chair]"),
        ("table; desk", "a green chair", "[table|green chair]"),
        ("traffic light", "trafic light", "traffic light"),
        ("traffic light", "trafic lamp", "traffic [light|lamp]"),
        ("to hit; play; make (calls)", "Make", "make"),
        ("Taiwan", "taiwan", "Taiwan"),
        ("you (plural)", "you plural", "you plural"),
        ("(question particle)", "question mark", "question [particle|mark]"),
    ] {
        assert_eq!(line(gloss, typed), shown, "{typed} for {gloss}");
    }
    for w in &pack() {
        for m in meanings(&w.en) {
            assert_eq!(line(&w.en, &m), m.split_whitespace().map(|x| x.trim_matches('.')).collect::<Vec<_>>().join(" "));
            let (want, got) = correction(&w.en, &format!("{m} elephant"));
            assert_eq!(got.len(), want.len() + 1, "{m}");
            assert_eq!(line(&w.en, &format!("{m} elephant")).matches('[').count(), 1, "{m}");
        }
    }
    let all = pack();
    for (w, other) in all.iter().flat_map(|w| all.iter().map(move |o| (w, &o.en))) {
        let marked = line(&w.en, other).contains('[');
        assert!(marked || gloss_match(other, &w.en), "{other} is wrong for {}, and nothing is marked", w.en);
    }
    let mut h = Host::with(list(&[("哥哥", "ㄍㄜ ˙ㄍㄜ", "older brother")]));
    h.click("The meaning");
    h.click("Start");
    h.type_into(MEANING, "older sister");
    h.key("Enter");
    assert_eq!((with_class(&h, "bad"), with_class(&h, "good")), (vec!["sister".to_string()], vec!["older".to_string()]));
    assert_eq!(h.last().error_type, Some(ErrorType::Meaning));
}

#[test]
fn every_meaning_of_every_word_is_accepted() {
    for w in &pack() {
        let all = meanings(&w.en);
        assert!(!all.is_empty(), "{}", w.en);
        for m in all {
            assert!(gloss_match(&m, &w.en) && judge(Ask::Meaning, w, &m) == Outcome::Right, "{m} for {}", w.en);
        }
    }
}

#[test]
fn the_example_in_the_field_is_never_the_answer() {
    let bases = |hint: &str| -> Vec<String> {
        let said = hint.strip_prefix("Like ").unwrap().replace(" or ", ", ");
        let all: Vec<Syl> = said.split(", ").map(|e| read(e, &[]).unwrap().1.remove(0)).collect();
        assert!(all.len() == 3 && all.iter().all(|s| *s == all[0]), "{hint}");
        all.into_iter().map(|s| s.base).collect()
    };
    for turn in 0..ROUND {
        let words = pack().into_iter().map(|w| w.syl);
        for syl in words.chain(["mǎ", "dà rén", "hǎo kàn", "mǎ dá rén hǎo lái"].map(syllables)) {
            let hint = example(&syl, turn);
            assert!(syl.iter().all(|s| !bases(&hint).contains(&s.base)), "{hint} for {}", join_pinyin(&syl));
        }
        assert!(!example(&syllables("mǎ dá rén hǎo lái kàn"), turn).contains("Like"));
    }
    let mut h = Host::with(horse());
    h.click("Start");
    let hint = h.attr("answer", "placeholder").unwrap();
    assert!(!hint.contains("ma") && !hint.contains('ㄇ'), "{hint}");
    let mut h = Host::new();
    h.click("Start");
    let mut seen = BTreeSet::new();
    for _ in 0..h.app().run.ids.len() {
        seen.insert(h.attr("answer", "placeholder").unwrap());
        h.click("Show the answer");
        h.key("Enter");
    }
    assert!(seen.len() > 4, "an example that changes only for some words would point to the answer: {seen:?}");
}

#[test]
fn a_reading_that_people_in_taiwan_also_use_is_right() {
    let week = || list(&[("星期", "ㄒㄧㄥ ㄑㄧˊ", "week")]);
    let h = asked(week(), "xing1qi1");
    assert_eq!((h.state(), h.last().correct, h.last().error_type), ("correct", Some(true), None));
    assert!(h.shows("People in Taiwan also say it this way. The reading taught in Taiwan is xīngqí."), "{}", h.text());
    assert!(with_class(&h, "bad").is_empty());
    let h = asked(week(), "ㄒㄧㄥ ㄑㄧ");
    assert!(h.state() == "correct" && h.shows("The reading taught in Taiwan is ㄒㄧㄥ ㄑㄧˊ."), "{}", h.text());
    let h = asked(week(), "xing4 qi1");
    assert_eq!((h.state(), h.last().error_type), ("wrong", Some(ErrorType::Tone)), "the first tone is wrong for everybody");
    assert_eq!(judge(Ask::Sound, &pack().into_iter().find(|w| w.w == "星期").unwrap(), "xīngqī"), Outcome::AlsoSaid);
}

#[test]
fn tones_as_they_change_in_speech_are_right() {
    let h = asked(list(&[("你好", "ㄋㄧˇ ㄏㄠˇ", "hello")]), "ni2 hao3");
    assert_eq!((h.state(), h.last().correct), ("correct", Some(true)));
    assert!(h.shows("You typed the tones as they change in speech. The dictionary writes nǐhǎo."), "{}", h.text());
}

#[test]
fn each_syllable_appears_beside_its_character_while_it_is_typed() {
    let mut h = Host::with(list(&[("桌子", "ㄓㄨㄛ ˙ㄗ", "table")]));
    h.click("Start");
    assert!(beside(&h).is_empty());
    for (typed, shown) in [
        ("z", vec![]),
        ("zhu", vec!["zhu"]),
        ("zhuo", vec!["zhuo"]),
        ("zhuo4", vec!["zhuò"]),
        ("zhuo4 z", vec!["zhuò"]),
        ("zhuo4 zi5", vec!["zhuò", "zi"]),
        ("ㄓㄨ", vec!["zhū"]),
    ] {
        h.type_into(SOUND, typed);
        assert_eq!(beside(&h), shown, "{typed}");
    }
    h.type_into(SOUND, "zhuo4 zi5");
    h.key("Enter");
    assert_eq!(beside(&h), ["zhuō", "zi"], "after the check the right reading stands there");
}

#[test]
fn nothing_on_the_screen_gives_the_answer_before_the_check() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..h.app().run.ids.len() {
        let w = word(&h);
        for given in [&w.zy, &w.py, &join_pinyin(&w.syl), &numbers(&w.syl)] {
            assert!(!page(&h).contains(given.as_str()), "{given} is in the page: {}", page(&h));
        }
        assert!(h.shows(&w.en) && beside(&h).is_empty());
        assert!(!h.has_id("play") && !w.audio.is_empty());
        h.click("Show the answer");
        assert_eq!((h.state(), h.last().correct, h.last().hints_used), ("wrong", Some(false), Some(1)));
        assert!(h.shows(&w.syl[0].pinyin()) && h.controls().contains(&"Play the word".to_string()));
        h.key("Enter");
    }
    h.click("The meaning");
    h.key("Enter");
    for _ in 0..h.app().run.ids.len() {
        let w = word(&h);
        for given in meanings(&w.en) {
            let whole = |t: &str| format!(" {} ", t.split(|c: char| !c.is_alphanumeric()).collect::<Vec<_>>().join(" "));
            assert!(!whole(&page(&h)).contains(&whole(&given)), "{given} is in the page: {}", page(&h));
        }
        assert!(h.controls().contains(&"Play the word".to_string()), "the sound is not the answer here");
        h.type_into(MEANING, "nothing");
        h.key("Enter");
        assert!(w.en.split_whitespace().all(|part| h.shows(part)), "{} is not in {}", w.en, h.text());
        h.key("Enter");
    }
}

#[test]
fn the_word_is_heard_after_the_answer_in_a_voice_that_changes() {
    for mode in ["The sound", "The meaning"] {
        let mut h = Host::with(recorded(24));
        h.click(mode);
        h.click("Start");
        let mut voices = Vec::new();
        for n in 0..h.app().run.ids.len() {
            let w = word(&h);
            assert_eq!(h.played.len(), n, "nothing plays before the answer");
            h.click("Show the answer");
            let p = h.played.last().unwrap().clone();
            assert!(p.wait > 100.0 && p.wait <= 250.0 && p.clips[0].text == w.w);
            voices.push(w.audio.iter().position(|a| a.url == p.clips[0].url).unwrap());
            h.key("Enter");
        }
        assert!(voices.windows(2).all(|v| v[0] != v[1]), "{voices:?}");
        assert_eq!(h.not_preloaded, []);
        h.online(false);
        h.key("Enter");
        h.click("Show the answer");
        assert_eq!((h.not_preloaded.len(), h.played.last().unwrap().clips[0].text.clone()), (0, word(&h).w));
    }
}

#[test]
fn the_round_works_without_recordings() {
    for mode in ["The sound", "The meaning"] {
        let mut h = Host::with(unrecorded());
        h.click(mode);
        h.click("Start");
        for _ in 0..h.app().run.ids.len() {
            let w = word(&h);
            assert!(!h.has_id("play"));
            if mode == "The sound" {
                h.type_into(SOUND, &w.zy);
            } else {
                h.type_into(MEANING, &meanings(&w.en)[0]);
            }
            h.key("Enter");
            assert!(h.state() == "correct" && !h.has_id("play"));
            h.key("Enter");
        }
        assert!(h.state() == "done" && h.played.is_empty());
    }
}

#[test]
fn text_that_is_no_reading_or_has_no_tones_is_not_counted() {
    let mut h = Host::with(horse());
    h.click("Start");
    for (typed, says) in [("hello", "This is not pinyin or Zhuyin"), ("馬", "This is not pinyin or Zhuyin"), ("ma", "Add the tones")] {
        h.type_into(SOUND, typed);
        h.key("Enter");
        assert_eq!((h.state(), h.results().len()), ("typing", 0));
        assert!(h.shows(says), "{}", h.text());
    }
    h.type_into(SOUND, "ma3");
    assert!(!h.shows("Add the tones"));
    h.key("Enter");
    assert_eq!((h.state(), h.results().len()), ("correct", 1));
    assert_eq!(asked(list(&[("嗎", "˙ㄇㄚ", "question particle")]), "ma").state(), "correct", "this word has no tone");
}

#[test]
fn the_field_is_ready_for_typing_unless_the_zhuyin_keys_are_open() {
    let mut h = Host::new();
    h.click("Start");
    assert_eq!(h.focused(), Some("answer"));
    h.click("Show Zhuyin keys");
    h.click("Show the answer");
    h.click("Next");
    assert_ne!(h.focused(), Some("answer"), "a phone would put its own keyboard over the keys");
    for _ in 1..h.app().run.ids.len() {
        h.click("Show the answer");
        h.key("Enter");
    }
    h.click("The meaning");
    h.click("Practice again");
    assert_eq!(h.focused(), Some("answer"), "there are no keys for the meaning");
}

#[test]
fn a_round_has_eight_words_and_short_ones_come_first() {
    let mut h = Host::new();
    h.click("Start");
    assert_eq!(h.app().run.ids.len(), 8);
    let env = h.env();
    let len = |id: &String| env.words.iter().find(|w| w.id == *id).unwrap().syl.len();
    assert!(h.app().run.ids.iter().map(len).is_sorted());
}

#[test]
fn only_the_missed_words_come_again() {
    let mut h = Host::new();
    h.click("Start");
    let mut missed = BTreeSet::new();
    for n in 0..8 {
        let w = word(&h);
        if n % 3 == 0 {
            missed.insert(w.id.clone());
            h.click("Show the answer");
        } else {
            h.type_into(SOUND, &w.zy);
            h.key("Enter");
        }
        h.key("Enter");
    }
    h.click("Practice only these 3");
    assert_eq!(h.app().run.ids.iter().cloned().collect::<BTreeSet<_>>(), missed);
    for _ in 0..3 {
        h.click("Show the answer");
        h.key("Enter");
    }
    assert_eq!((h.state(), h.completes().len(), h.not_preloaded.len()), ("done", 2, 0));
}

#[test]
fn a_reload_keeps_the_typed_text_and_the_result() {
    let mut h = Host::new();
    h.click("Start");
    h.type_into(SOUND, "zhong1");
    let (id, text) = (h.app().run.id().to_string(), h.text());
    h.reload();
    assert_eq!((h.state(), h.app().run.id(), h.text()), ("typing", id.as_str(), text));
    h.click("Check");
    let told = h.text();
    h.reload();
    assert_eq!(h.text(), told);
    h.click("Next");
    h.click("Show the answer");
    let told = h.text();
    h.reload();
    assert_eq!(h.text(), told);
    assert_eq!(h.not_preloaded, []);
}

#[test]
fn a_word_without_a_meaning_is_never_asked() {
    let bare = |keep: usize| {
        let mut words = list(&[("馬", "ㄇㄚˇ", "horse"), ("桌子", "ㄓㄨㄛ ˙ㄗ", "table"), ("筆", "ㄅㄧˇ", "pen")]);
        words["vocab"]["items"].as_array_mut().unwrap().iter_mut().skip(keep).for_each(|w| w["gloss"] = json!("; "));
        words
    };
    let mut h = Host::with(bare(1));
    h.click("Start");
    assert_eq!(h.app().run.ids, ["馬"]);
    assert_eq!(Host::with(bare(0)).state(), "error");
}

#[test]
fn everyday_words_for_the_same_thing_are_right() {
    let env = Host::with(json!({ "options": { "lesson": 0 } })).env();
    let right = |w: &str, typed: &str| judge(Ask::Meaning, env.word(w).unwrap(), typed) == Outcome::Right;
    let pairs = [
        ("漂亮", "beautiful"),
        ("公車", "bus"),
        ("腳踏車", "bike"),
        ("手機", "cell phone"),
        ("捷運", "the MRT"),
        ("冰箱", "fridge"),
        ("會", "can"),
        ("看", "to see"),
    ];
    for (w, typed) in pairs {
        assert!(right(w, typed), "{typed} for {w}");
    }
    assert!(!right("漂亮", "ugly") && !right("公車", "train"));
    for line in include_str!("../src/also.txt").lines() {
        let (w, more) = line.split_once('=').unwrap();
        for typed in more.split("; ") {
            assert!(right(w, typed), "{typed} for {w}");
        }
    }
}

#[test]
fn the_field_keeps_the_focus_when_the_keys_open() {
    let mut h = Host::new();
    h.click("Start");
    for keys in ["Show Zhuyin keys", "Hide Zhuyin keys"] {
        h.click(keys);
        assert_eq!(h.focused(), Some("answer"));
    }
}
