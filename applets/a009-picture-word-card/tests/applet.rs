use a009_picture_word_card::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let (item, t) = h.app().now();
    let i = item.of.iter().position(|w| (*w == t.word.w) == right).unwrap();
    h.click_id(&format!("opt-{i}"));
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            let (item, t) = h.app().now();
            let key = item.of.iter().position(|w| *w == t.word.w).unwrap() + 1;
            h.key(&key.to_string());
        } else {
            answer(h, n % 4 != 2);
        }
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, true);
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn both_ways_come_in_a_round_and_the_english_waits() {
    let mut h = Host::new();
    assert!(h.app().all.len() >= 40, "{}", h.app().all.len());
    h.click("Start");
    let mut seen = [false; 2];
    for _ in 0..h.app().run.ids.len() {
        let (item, t) = h.app().now();
        seen[usize::from(item.named)] = true;
        assert!(item.of.len() == 4);
        let why = format!("“{}”", t.word.en);
        assert!(!h.all_text().contains(&why));
        answer(&mut h, true);
        assert!(h.all_text().contains(&why));
        h.click_id("next");
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn a_cup_is_never_beside_a_cup_of_coffee() {
    let h = Host::new();
    for (w, not) in [("杯子", "咖啡"), ("咖啡", "杯子"), ("茶", "咖啡"), ("水", "杯子"), ("車子", "公車")] {
        let t = h.app().all.iter().find(|t| t.word.w == w).unwrap();
        for seed in 0..60 {
            let of = t.fresh(&mut Rng::new(seed)).of;
            assert!(of.len() == 4 && !of.iter().any(|x| x == not), "{w}: {of:?}");
        }
    }
}
