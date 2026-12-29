use a016_keyboard_trainer::typing::{Layout, Press, a_minute, all_keys, can_be_typed, keys, to_practice};
use a016_keyboard_trainer::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::lang::keyboard::ROWS;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn id(c: char) -> String {
    if c == ' ' { "key-space".into() } else { format!("key-{:x}", c as u32) }
}
fn word(h: &Host) -> Word {
    h.app().word(&h.env()).unwrap().clone()
}
fn type_word(h: &mut Host, by_hand: bool) {
    while let Some(c) = h.app().wanted(&h.env()) {
        let last = all_keys(h.app().layout, &word(h)).len() == h.app().typed + 1;
        let code = ROWS.iter().flat_map(|r| r.iter()).find(|k| k.zhuyin == c).map_or("Space", |k| k.code);
        match (by_hand, h.app().layout) {
            (true, _) => h.click_id(&id(c)),
            (_, Layout::Pinyin) => h.key(&c.to_string()),
            (_, Layout::Zhuyin) => h.key_code(if c == ' ' { " " } else { "x" }, code),
        }
        h.wait(300.0);
        if last && h.app().layout == Layout::Zhuyin {
            return;
        }
    }
    let at = h.app().choices(&h.env()).iter().position(|c| *c == word(h).w).unwrap();
    h.key_code(&(at + 1).to_string(), &format!("Digit{}", at + 1));
}
fn slip(h: &mut Host) {
    let c = h.app().wanted(&h.env()).unwrap();
    h.click_id(&id(if c == 'q' || c == 'ㄆ' { 'w' } else { 'q' }));
}
fn play(h: &mut Host) {
    h.click("Start");
    slip(h);
    h.click_id("play");
    while h.state() != "done" {
        let by_hand = h.app().run.at().is_multiple_of(2);
        type_word(h, by_hand);
    }
    h.click_id("missed");
    type_word(h, false);
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn zhuyin_goes_word_after_word_on_the_real_keys() {
    let mut h = Host::new();
    h.click("Zhuyin");
    h.click("Start");
    let c = h.app().wanted(&h.env()).unwrap();
    assert!(h.shows("space bar") || h.shows("A new key"), "a new key is marked");
    type_word(&mut h, false);
    assert!(h.app().known.contains(&c) && h.app().run.at() == 1 && h.last().correct == Some(true));
    while h.state() != "done" {
        type_word(&mut h, false);
    }
    assert!(h.shows("10 words, and every key right") && h.shows("200 keys a minute"));
}

#[test]
fn space_is_the_first_tone_even_on_a_drawn_key() {
    let mut h = Host::new();
    h.click("Zhuyin");
    h.click("Start");
    for _ in 0..200 {
        match h.app().wanted(&h.env()) {
            Some(' ') => break,
            Some(c) => h.click_id(&id(c)),
            None => return,
        }
    }
    let typed = h.app().presses.len();
    h.key_code(" ", "Space");
    assert_eq!(h.app().presses.len(), typed + 1);
}

#[test]
fn keys_of_a_word() {
    let h = Host::new();
    let env = h.env();
    let of = |l, w: &str| all_keys(l, env.everyday().iter().find(|x| x.w == w).unwrap()).into_iter().collect::<String>();
    assert_eq!(of(Layout::Zhuyin, "爸爸"), "ㄅㄚˋㄅㄚ˙");
    assert_eq!(of(Layout::Pinyin, "爸爸"), "baba");
    assert_eq!(keys(Layout::Zhuyin, &Syl::new("shu", 1).unwrap()), ['ㄕ', 'ㄨ', ' ']);
    assert_eq!(keys(Layout::Pinyin, &Syl::new("nü", 3).unwrap()), ['n', 'v']);
    assert_eq!(keys(Layout::Pinyin, &Syl::new("qu", 4).unwrap()), ['q', 'u']);
    let left: Vec<&str> = env.words.iter().filter(|w| !can_be_typed(w)).map(|w| w.w.as_str()).collect();
    assert!(left.len() * 20 < env.words.len(), "{left:?}");
}

#[test]
fn a_wrong_word_is_not_taken() {
    let mut h = Host::new();
    h.click("Start");
    while h.state() != "done" {
        while let Some(c) = h.app().wanted(&h.env()) {
            h.key(&c.to_string());
        }
        let (all, w) = (h.app().choices(&h.env()), word(&h).w);
        assert!(all.contains(&w) && all.len() <= 5);
        if let Some(other) = all.iter().position(|c| *c != w) {
            let at = h.app().run.at();
            h.click_id(&format!("cand-{other}"));
            assert!(h.app().run.at() == at && h.shows("Not that one"));
            return;
        }
        h.click_id("cand-0");
    }
}

#[test]
fn slow_and_missed_keys_come_back() {
    let press = |key, ms, missed| Press { key, ms, missed };
    let all = [press('a', 200, false), press('b', 900, false), press('c', 200, true), press('d', 200, false)];
    assert_eq!(to_practice(&all), ['c', 'b']);
    assert_eq!(a_minute(&all), None);
    assert_eq!(a_minute(&[press('a', 500, false); 8]), Some(120));
}
