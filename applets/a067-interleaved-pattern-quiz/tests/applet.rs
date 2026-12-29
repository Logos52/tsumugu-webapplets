use a067_interleaved_pattern_quiz::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) -> usize {
    let (offer, t) = h.app().now();
    let good = t.0.right();
    let i = offer.of.iter().position(|o| (*o == good) == right).unwrap();
    h.click_id(&format!("opt-{i}"));
    i
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            let (offer, t) = h.app().now();
            let good = t.0.right();
            let key = offer.of.iter().position(|o| *o == good).unwrap() + 1;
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
fn the_patterns_come_mixed() {
    let mut h = Host::new();
    h.click("Start");
    let kinds: Vec<usize> = h.app().run.ids.iter().map(|id| h.app().task(id).0.1).collect();
    assert!(kinds.windows(2).all(|k| k[0] != k[1]), "{kinds:?}");
}

#[test]
fn the_missing_word_and_the_english_wait_for_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    let t = h.app().now().1.0.0.clone();
    assert!(!h.shows(&t.en));
    answer(&mut h, true);
    assert!(h.shows(&t.en) && h.last().correct == Some(true));
}
