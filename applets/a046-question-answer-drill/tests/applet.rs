use a046_question_answer_drill::*;
use ts_kit::build::play::{every, lay, round};
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn only(id: &str) -> Host {
    let one = Host::new().app().task(id).0.0.clone();
    let mut h = Host::with(json!({ "packs": { "drills": {
        "version": 1, "substitution": [], "expansion": [], "qa": [one], "slots": { "subjects": [], "times": [], "places": [], "verbs": [] }, "sorts": [], "explorers": []
    } } }));
    h.click("Start");
    h
}
fn say(h: &mut Host, words: &[&str]) {
    let all = h.app().now().1.0.goal().words();
    let row: Vec<usize> = words.iter().map(|w| all.iter().position(|t| t.w == *w).unwrap_or_else(|| panic!("no tile {w}"))).collect();
    lay(h, &row);
    h.click_id("check");
}

#[test]
fn shared() {
    shared_checks::<App>(round);
}

#[test]
fn every_question_can_be_answered_with_its_word() {
    every::<Reply>();
    let all = &Host::new().app().all.iter().map(|t| t.0.0.clone()).collect::<Vec<_>>();
    assert_eq!(all.len(), 20);
    for t in all {
        assert!(ts_kit::packs::bare(&t.show).contains(&t.cue), "{}", t.id);
    }
}

#[test]
fn a_short_answer_counts() {
    let mut h = only("qa-like-cats");
    say(&mut h, &["喜歡"]);
    assert!(h.last().correct == Some(true) && h.shows("Also right:"), "{}", h.text());
}

#[test]
fn an_answer_without_the_word_says_so() {
    let mut h = only("qa-cold-today");
    say(&mut h, &["今天", "冷"]);
    assert!(h.last().correct == Some(false) && h.shows("The answer has to use 不."), "{}", h.text());
    let mut h = only("qa-like-cats");
    say(&mut h, &["你", "喜歡", "貓"]);
    assert!(h.last().correct == Some(false) && h.shows("嗎 is not used in the answer."), "{}", h.text());
}
