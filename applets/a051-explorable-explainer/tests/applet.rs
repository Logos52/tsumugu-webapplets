use a051_explorable_explainer::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::text;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn turn(h: &mut Host, set: &[usize]) {
    for (c, o) in set.iter().enumerate() {
        h.click_id(&format!("turn-{c}-{o}"));
    }
}
fn answer(h: &mut Host, right: bool) {
    h.click_id("ask");
    let (_, t) = h.app().now();
    let item = h.app().now().0.clone();
    let goal = t.goal(&item).set.clone();
    if right {
        turn(h, &goal);
    }
    h.click_id("check");
}
fn play(h: &mut Host) {
    h.click("Start");
    h.click_id("turn-0-1");
    for n in 0..h.app().run.ids.len() {
        answer(h, n != 1);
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
fn every_way_the_switches_can_stand_has_its_sentence() {
    let h = Host::new();
    for m in &h.app().all {
        let all: usize = m.0.controls.iter().map(|c| c.options.len()).product();
        assert_eq!(m.0.views.len(), all, "{}", m.0.id);
        for v in &m.0.views {
            assert_eq!(m.view_of(&v.set).set, v.set);
        }
    }
}

#[test]
fn a_switch_changes_the_sentence_and_asking_hides_the_english() {
    let mut h = Host::new();
    h.click("Start");
    let first = h.app().now().1.clone();
    h.click_id("turn-0-1");
    let item = h.app().now().0.clone();
    assert!(item.set[0] == 1 && h.shows(&first.view_of(&item.set).en));
    h.click_id("ask");
    let item = h.app().now().0.clone();
    let (now, goal) = (first.view_of(&item.set).clone(), first.goal(&item).clone());
    assert!(now.set != goal.set && h.shows(&goal.en));
    assert!(now.en == goal.en || !h.shows(&now.en));
    assert!(text(&now.t) != text(&goal.t), "{}", text(&now.t));
}
