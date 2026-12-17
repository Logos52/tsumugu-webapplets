use a016_keyboard_trainer::keys::{self, Layout};
use a016_keyboard_trainer::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::lang::keyboard::{Composer, ROWS, SPACE, from_code};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn line(h: &Host) -> Vec<char> {
    h.app().line(&h.env())
}
fn due(h: &Host) -> char {
    line(h)[h.app().item().at]
}
/// Presses the key of the real keyboard that has this zhuyin symbol.
fn real(h: &mut Host, c: char) {
    let k = ROWS.into_iter().flatten().chain([&SPACE]).find(|k| k.zhuyin == c).unwrap();
    h.key_code(&k.latin.to_string(), k.code);
}
/// The id of a key on the screen.
fn id(c: char) -> String {
    if c == ' ' { "key-first".into() } else { format!("key-{:x}", c as u32) }
}
fn finish_word(h: &mut Host) {
    while h.state() == "typing" {
        let c = due(h);
        real(h, c);
        h.wait(180.0);
    }
}

/// A round on the real keyboard, with one mistake on the screen, one on the keyboard and one
/// pause. ㄅ and Delete are at the same place on a wide and on a narrow screen.
fn round(h: &mut Host) {
    h.click("Start");
    h.settle(2500.0);
    for n in 0..h.app().run().ids.len() {
        match n {
            0 => {
                assert_ne!(due(h), 'ㄅ');
                h.click_id("key-3105");
                h.click_id("key-back");
                h.focus("typing");
            }
            1 => h.wait(3200.0),
            2 => {
                let c = if due(h) == 'ㄎ' { 'ㄋ' } else { 'ㄎ' };
                real(h, c);
                h.wait(400.0);
            }
            _ => {}
        }
        finish_word(h);
        if n == 0 {
            h.wait(400.0);
        }
        h.key("Enter");
        if n == 4 {
            h.click("Play the word");
            h.settle(2500.0);
            assert_eq!(h.focused(), Some("typing"));
        }
    }
}

fn play(h: &mut Host) {
    h.click("Always");
    h.click("After a pause");
    round(h);
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn a_round_in_pinyin() {
    let mut h = Host::new();
    h.click("Pinyin");
    h.click("Always");
    h.click("Start");
    for n in 0..h.app().run().ids.len() {
        if n == 1 {
            h.key_code("7", "Digit7");
            h.key_code(if due(&h) == 'k' { "g" } else { "k" }, "");
            h.wait(400.0);
        }
        while h.state() == "typing" {
            let c = due(&h);
            let c = if c == 'ü' { 'v' } else { c };
            let code = if c.is_ascii_digit() { format!("Digit{c}") } else { format!("Key{}", c.to_ascii_uppercase()) };
            h.key_code(&c.to_string(), &code);
            h.wait(if h.state() == "typing" && due(&h) == 'a' { 900.0 } else { 120.0 });
        }
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
    assert_eq!(h.results().iter().filter(|r| r.correct == Some(false)).count(), 1);
    h.keep("play-pinyin");
}

#[test]
fn zhuyin_is_the_default_and_pinyin_is_a_toggle() {
    let mut h = Host::new();
    assert_eq!(h.app().layout(), Layout::Zhuyin);
    h.click("Start");
    let shown: String = line(&h).iter().map(|c| keys::shown(*c)).collect();
    assert!(shown.chars().all(|c| ('ㄅ'..='ㄩ').contains(&c) || "ˉˊˇˋ˙".contains(c)), "{shown}");
    for c in shown.chars() {
        assert!(h.text().contains(c), "{c} is on the screen");
    }
    assert!(h.controls().contains(&"ㄅ".to_string()));
    for tone in ["ˊ second tone", "ˇ third tone", "ˋ fourth tone", "˙ neutral tone", "first tone"] {
        assert!(h.controls().iter().any(|c| c.starts_with(tone)), "{tone}: {:?}", h.controls());
    }

    let mut h = Host::new();
    h.click("Pinyin");
    h.click("Start");
    assert!(line(&h).iter().all(|c| c.is_ascii_alphanumeric() || *c == 'ü'));
    assert!(h.controls().contains(&"b".to_string()) && !h.controls().contains(&"ㄅ".to_string()));
}

/// The tones of both layouts, for every word of the list: what the learner types is the
/// word's reading.
#[test]
fn the_keys_of_every_word_spell_its_reading() {
    let h = Host::new();
    let env = h.env();
    let mut seen = BTreeSet::new();
    for w in &env.words {
        let mut c = Composer::new();
        let mut typed = Vec::new();
        for k in Layout::Zhuyin.parts(&w.w, &w.syl).iter().flat_map(|p| &p.keys) {
            seen.insert(*k);
            typed.extend(c.push(*k));
        }
        assert_eq!(typed.join(" "), w.zy, "{}", w.w);
        let typed: Vec<String> = Layout::Pinyin.parts(&w.w, &w.syl).iter().map(|p| p.keys.iter().collect::<String>()).collect();
        let syl: Vec<Syl> = typed.iter().flat_map(|s| ts_kit::lang::syllable::parse_pinyin(s).unwrap()).collect();
        assert_eq!(syl, w.syl, "{}", w.w);
    }
    for tone in " ˊˇˋ˙".chars() {
        assert!(seen.contains(&tone));
    }
}

/// Every key of the standard Taiwan layout types its symbol, whatever letter the system gives it.
#[test]
fn physical_keys_follow_the_standard_layout() {
    let press = |key: &str, code: &str| Layout::Zhuyin.read(&Event { key: key.into(), code: code.into(), ..Event::default() });
    for k in ROWS.into_iter().flatten().chain([&SPACE]) {
        assert_eq!(press(&k.latin.to_string(), k.code), from_code(k.code));
        assert_eq!(press(&k.zhuyin.to_string(), k.code), Some(k.zhuyin), "with a zhuyin layout switched on");
    }
    let rows: Vec<String> = ROWS.iter().map(|r| r.iter().map(|k| k.zhuyin).collect()).collect();
    assert_eq!(rows, ["ㄅㄉˇˋㄓˊ˙ㄚㄞㄢㄦ", "ㄆㄊㄍㄐㄔㄗㄧㄛㄟㄣ", "ㄇㄋㄎㄑㄕㄘㄨㄜㄠㄤ", "ㄈㄌㄏㄒㄖㄙㄩㄝㄡㄥ"]);
    assert_eq!(press("Enter", "Enter"), None);

    // Every word of the list, typed on the real keyboard.
    let mut h = Host::with(json!({ "options": { "rounds": 1000 } }));
    h.strict = false;
    h.click("Start");
    let n = h.env().words.len();
    for _ in 0..n {
        for c in line(&h) {
            real(&mut h, c);
        }
        assert_eq!(h.state(), "word-right");
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
    assert_eq!(h.results().len(), n);
    assert!(h.results().iter().all(|r| r.correct == Some(true)));
}

#[test]
fn pinyin_on_the_real_keyboard() {
    let mut h = Host::with(json!({ "options": { "layout": "pinyin" }, "vocab": { "version": 1, "source": "student", "items": [
        { "id": "a", "hanzi": "女人", "zhuyin": "ㄋㄩˇ ㄖㄣˊ", "gloss": "woman" }
    ]}}));
    h.click("Start");
    for (key, code) in [("n", "KeyN"), ("v", "KeyV"), ("3", "Digit3"), ("ㄖ", "KeyR"), ("e", "KeyE"), ("n", "KeyN"), ("2", "Digit2")] {
        h.key_code(key, code);
    }
    assert_eq!(h.state(), "word-right");
    assert_eq!(h.last().detail.as_ref().unwrap()["mode"], "pinyin");
}

#[test]
fn done_shows_characters_per_minute_and_accuracy() {
    // 買 has three keys and 賣 has three: the round has 2 characters and 6 right presses.
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "a", "hanzi": "買", "zhuyin": "ㄇㄞˇ", "gloss": "to buy" },
        { "id": "b", "hanzi": "賣", "zhuyin": "ㄇㄞˋ", "gloss": "to sell" }
    ]}}));
    h.click("Start");
    let t = h.now;
    for c in line(&h) {
        h.wait(1000.0);
        real(&mut h, c);
    }
    let first = h.now - t;
    h.key("Enter");
    let t = h.now;
    for c in ['ㄅ', 'ㄅ'] {
        h.wait(500.0);
        real(&mut h, c);
    }
    for c in line(&h) {
        h.wait(1000.0);
        real(&mut h, c);
    }
    assert_eq!(h.state(), "word-wrong");
    let spent = first + h.now - t;
    h.key("Enter");
    assert_eq!(h.state(), "done");
    let cpm = (2.0 / (spent / 60_000.0)).round();
    assert_eq!(cpm, 17.0, "2 characters in 7 seconds");
    assert!(h.text().contains("17 characters per minute"), "{}", h.text());
    assert!(h.text().contains("75%"), "6 of 8 presses were right: {}", h.text());
    let c = &h.completes()[0];
    assert_eq!((&c["charactersPerMinute"], &c["accuracy"]), (&json!(17), &json!(75.0)));
}

#[test]
fn done_names_the_slow_keys() {
    let mut h = Host::new();
    h.click("Start");
    // ㄧ is found late, and one key is missed.
    for n in 0..h.app().run().ids.len() {
        if n == 0 {
            real(&mut h, 'ㄦ');
        }
        while h.state() == "typing" {
            let c = due(&h);
            h.wait(if c == 'ㄧ' { 2000.0 } else { 300.0 });
            real(&mut h, c);
        }
        h.key("Enter");
    }
    let slow: Vec<char> = h.app().slow().iter().map(|s| s.0).collect();
    assert_eq!(slow.first(), Some(&'ㄧ'), "{slow:?}");
    let t = h.text();
    assert!(t.contains("Slow keys") && t.contains("2.0 s") && t.contains("1 wrong") && t.contains("U key"), "{t}");
}

#[test]
fn the_next_key_is_marked_after_a_pause() {
    let mut h = Host::new();
    h.click("Start");
    let marked = |h: &Host| h.attr(&id(due(h)), "class").is_some_and(|c| c.contains("hint"));
    h.wait(2500.0);
    assert!(!marked(&h));
    h.wait(700.0);
    assert!(marked(&h), "the key is on the page that is open, and it is marked");
    let c = due(&h);
    h.click_id(&id(c));
    assert!(!marked(&h));
    finish_word(&mut h);
    assert_eq!(h.last().hints_used, Some(1));
    assert_eq!(h.last().correct, Some(true));
}

#[test]
fn a_wrong_key_is_named_and_does_not_go_in() {
    let mut h = Host::new();
    h.click("Start");
    let at = h.app().item().at;
    real(&mut h, 'ㄦ');
    assert_eq!((h.app().item().at, h.state()), (at, "typing"));
    assert!(h.text().contains("You pressed ㄦ. Next is"), "{}", h.text());
    finish_word(&mut h);
    assert_eq!(h.state(), "word-wrong");
    assert!(h.text().contains("1 wrong key"));
    assert_eq!(h.last().correct, Some(false));
    h.wait(5000.0);
    assert_eq!(h.state(), "word-wrong", "the learner has time to read what was wrong");
}

#[test]
fn the_next_word_comes_by_itself_after_a_right_one() {
    let mut h = Host::new();
    h.click("Start");
    finish_word(&mut h);
    assert_eq!(h.state(), "word-right");
    h.wait(800.0);
    assert_eq!((h.state(), h.app().run().at()), ("typing", 1));
}

/// Every word of a round with the keys on the screen, on a wide and on a narrow page.
#[test]
fn the_keys_on_the_screen_are_enough() {
    for (width, layout) in [(360.0, "zhuyin"), (1000.0, "zhuyin"), (360.0, "pinyin"), (1000.0, "pinyin")] {
        let mut h = Host::with(json!({ "options": { "layout": layout } }));
        h.engine.width = width;
        h.click("Start");
        for _ in 0..h.app().run().ids.len() {
            while h.state() == "typing" {
                let c = due(&h);
                h.click_id(&id(c));
            }
            assert_eq!(h.state(), "word-right");
            h.click_id("next");
        }
    }
}

/// After a press with the mouse the key has the focus. Space then types the first tone and
/// does not press that key.
#[test]
fn space_is_the_first_tone_wherever_the_focus_is() {
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "a", "hanzi": "他", "zhuyin": "ㄊㄚ", "gloss": "he" }
    ]}}));
    h.click("Start");
    h.click_id(&id('ㄊ'));
    h.click_id(&id('ㄚ'));
    h.strict = false;
    h.key_code(" ", "Space");
    assert_eq!(h.state(), "word-right");
}

#[test]
fn a_reload_keeps_the_word_and_the_time() {
    let mut h = Host::new();
    h.click("Start");
    h.wait(900.0);
    let c = due(&h);
    real(&mut h, c);
    let (item, id) = (h.app().item().clone(), h.app().run().id().to_string());
    h.reload();
    h.wait(50.0);
    assert_eq!((h.app().item(), h.app().run().id(), h.state()), (&item, id.as_str(), "typing"));
    finish_word(&mut h);
    assert!(h.last().duration_ms.unwrap() >= 900.0, "the time before the reload counts");
}

#[test]
fn a_word_whose_reading_does_not_fit_its_characters() {
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "a", "hanzi": "哪兒", "zhuyin": "ㄋㄚˇ", "gloss": "where" }
    ]}}));
    h.click("Start");
    finish_word(&mut h);
    assert_eq!(h.last().correct, Some(true));
}
