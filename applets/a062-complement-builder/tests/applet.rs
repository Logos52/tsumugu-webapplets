use a062_complement_builder::*;
use ts_kit::build::play::{every, lay, round};
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::GrammarPack;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn only(id: &str) -> Host {
    let h = Host::new();
    let mut all = h.env().pack::<GrammarPack>("grammar").unwrap().complements.unwrap();
    all.targets.retain(|t| t.parts.concat() == id);
    let mut h = Host::with(json!({ "packs": { "grammar": { "version": 1, "complements": all } } }));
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
fn every_verb_has_its_own_words_beside_it() {
    every::<Form>();
    let h = Host::new();
    let all: Vec<Form> = h.app().all.iter().map(|t| t.0.clone()).collect();
    assert_eq!(all.len(), 24);
    let goals: Vec<Goal> = all.iter().map(|t| t.goal()).collect();
    for (t, g) in all.iter().zip(&goals) {
        assert_eq!(g.extra.len(), 3, "{}", t.id);
        let has = |w: &str| g.words().iter().any(|t| t.w == w);
        let twin = all.iter().find(|o| o.id != t.id && o.of.en == t.of.en && o.of.parts.iter().all(|w| has(w)));
        assert!(twin.is_none(), "{}", t.id);
    }
}

#[test]
fn a_known_mistake_gets_its_own_reason() {
    let mut h = only("看得懂");
    say(&mut h, &["看", "懂", "得"]);
    assert!(h.shows("得 goes between the verb and the ending, not after the ending: 看得懂."), "{}", h.text());
    let mut h = only("找不到");
    say(&mut h, &["不", "找", "到"]);
    assert!(h.shows("不 before the verb does not mean cannot."), "{}", h.text());
}

#[test]
fn the_parts_and_an_example_come_after_the_check() {
    let mut h = only("走不動");
    assert!(!h.has_id("bits") && h.shows("too tired to walk any more"));
    say(&mut h, &["走", "不", "動"]);
    assert!(h.has_id("bits") && h.shows("have the strength to move") && h.shows("I am too tired. I cannot walk any more."));
}
