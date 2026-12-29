use a069_find_and_fix::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn fix(h: &mut Host, e: usize, right: bool) {
    let at = h.app().now().1.0.errors[e].at;
    h.click_id(&format!("word-{at}"));
    choose(h, e, right);
}
fn choose(h: &mut Host, e: usize, right: bool) {
    let i = h.app().now().0.order[e].iter().position(|i| (*i == 0) == right).unwrap();
    h.click_id(&format!("opt-{i}"));
}
fn answer(h: &mut Host, slips: usize) {
    for e in 0..h.app().now().0.fixed.len() {
        fix(h, e, e >= slips);
    }
}
fn play(h: &mut Host) {
    h.click("Start");
    h.click_id("word-0");
    answer(h, 1);
    h.click_id("next");
    h.click("Show me one");
    choose(h, 0, true);
    for e in 1..h.app().now().0.fixed.len() {
        fix(h, e, true);
    }
    h.click_id("next");
    answer(h, 0);
    h.click_id("next");
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, 0);
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn no_wrong_choice_is_also_right() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), 6);
    for t in &h.app().all {
        for (e, planted) in t.0.errors.iter().enumerate() {
            let choices = t.choices(e);
            assert!(planted.accept.iter().any(|a| a == choices[0]), "{} {e}", t.0.id);
            assert!(choices[1..].iter().all(|w| !planted.accept.iter().any(|a| a == w) && *w != t.0.t[planted.at].w), "{} {e}", t.0.id);
        }
    }
}

#[test]
fn a_word_that_is_right_says_so_and_costs_nothing() {
    let mut h = Host::new();
    h.click("Start");
    h.click_id("word-0");
    assert!(h.shows("is right here. Look for another word.") && h.results().is_empty());
    answer(&mut h, 0);
    assert!(h.last().correct == Some(true) && h.shows("You found them all"));
}

#[test]
fn a_word_shown_or_fixed_wrongly_is_not_your_own() {
    let mut h = Host::new();
    h.click("Start");
    let n = h.app().now().0.fixed.len();
    h.click("Show me one");
    choose(&mut h, 0, true);
    assert!(h.shows(&format!("{} mistakes left", n - 1)));
    fix(&mut h, 1, false);
    assert!(h.shows("Not that one."));
    for e in 2..n {
        fix(&mut h, e, true);
    }
    assert!(h.last().correct == Some(false) && h.shows(&format!("{} of {n} on your own", n - 2)), "{}", h.text());
}
