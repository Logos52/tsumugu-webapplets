use a068_grammaticality_judgment::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn lay(h: &mut Host, words: &[usize]) {
    for w in words {
        let tile = h.app().now().0.built.mix.iter().position(|m| m == w).unwrap();
        h.click_id(&format!("tile-{tile}"));
    }
    h.click("Check");
}
fn answer(h: &mut Host, sees: bool, repairs: bool) {
    let (ok, need) = (h.app().now().1.0.ok, h.app().now().1.goal().need());
    h.click_id(if ok == sees { "opt-0" } else { "opt-1" });
    if !ok && sees {
        let row: Vec<usize> = (0..if repairs { need } else { need - 1 }).collect();
        lay(h, &row);
    }
}
fn play(h: &mut Host) {
    h.click("Start");
    let (mut slips, mut repairs) = (0, 0);
    while h.state() != "done" {
        let ok = h.app().now().1.0.ok;
        if ok {
            slips += 1;
            answer(h, slips != 2, true);
        } else {
            repairs += 1;
            answer(h, repairs != 1, repairs != 2);
        }
        h.key("Enter");
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, true, true);
        h.click_id("next");
    }
}
fn only(id: &str) -> Host {
    let one = Host::new().app().task(id).0.clone();
    let mut h = Host::with(json!({ "packs": { "grammar": { "version": 1, "judge": [one] } } }));
    h.click("Start");
    h
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn a_round_is_half_right_and_half_wrong() {
    let mut h = Host::new();
    h.click("Start");
    let ok = h.app().run.ids.iter().filter(|id| h.app().task(id).0.ok).count();
    assert_eq!((h.app().run.ids.len(), ok), (8, 4));
}

#[test]
fn every_mistake_can_be_repaired() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), 26);
    for t in h.app().all.iter().filter(|t| !t.0.ok) {
        let goal = t.goal();
        assert!(goal.takes(&(0..goal.need()).collect::<Vec<_>>()), "{}", t.0.id);
        assert!(
            !t.0.show.iter().filter(|t| !t.is_punct()).map(|t| &t.w).eq(t.0.t.iter().filter(|t| !t.is_punct()).map(|t| &t.w)),
            "{}",
            t.0.id
        );
    }
}

#[test]
fn seeing_the_mistake_opens_the_repair() {
    let mut h = only("jd-02");
    assert!(!h.has_id("check"));
    h.click_id("opt-1");
    assert!(h.state() == "answering" && h.shows("Now repair it.") && h.has_id("check"));
    lay(&mut h, &[0, 1, 2, 3, 4]);
    assert_eq!((h.last().correct, h.last().note("chosen")), (Some(true), Some("我有三本書。")));

    let mut h = only("jd-02");
    h.click_id("opt-0");
    assert!(h.last().correct == Some(false) && h.shows("Say it like this:") && h.shows("There is a mistake in it"));

    let mut h = only("jd-01");
    h.click_id("opt-1");
    assert!(h.last().correct == Some(false) && h.shows("This one is right"));
}
