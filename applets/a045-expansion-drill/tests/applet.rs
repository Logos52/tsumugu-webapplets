use a045_expansion_drill::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn place(h: &Host, right: bool) -> usize {
    let t = h.app().now().1;
    (0..t.from.len()).rev().find(|at| t.of.gaps.contains(at) == right).unwrap()
}
fn answer(h: &mut Host, right: bool) {
    let at = place(h, right);
    h.click_id(&format!("place-{at}"));
    h.key("Enter");
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        match n {
            1 => answer(h, false),
            2 => {
                let at = place(h, true);
                h.drag("add", &format!("place-{at}"), 0);
                h.click("Check");
            }
            3 => {
                h.click_id("place-0");
                answer(h, true);
            }
            _ => answer(h, true),
        }
        h.click_id("next");
    }
    h.click_id("missed");
    answer(h, true);
    h.click_id("next");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_part_has_a_place_and_a_wrong_one() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), 37);
    for t in &h.app().all {
        assert!(t.of.gaps.iter().all(|at| *at < t.from.len()), "{}", t.id);
        assert!((0..t.from.len()).any(|at| !t.of.gaps.contains(&at)), "{}", t.id);
        let shown = ts_kit::packs::bare(&t.of.t);
        let made = |at: &usize| ts_kit::packs::bare(&ts_kit::places::with(&t.from, &t.of.add, *at)) == shown;
        assert!(t.of.gaps.iter().any(made), "{}", t.id);
    }
}

#[test]
fn a_sentence_grows_in_order() {
    let mut h = Host::new();
    h.click("Start");
    let ids = h.app().run.ids.clone();
    let sets: Vec<&str> = ids.iter().map(|id| id.split('/').next().unwrap()).collect();
    assert_eq!(sets.iter().collect::<BTreeSet<_>>().len(), 2);
    for (i, id) in ids.iter().enumerate().skip(1) {
        let nth = |id: &str| id.split('/').nth(1).unwrap().parse::<usize>().unwrap();
        assert!(nth(id) == 1 || (sets[i] == sets[i - 1] && nth(id) == nth(&ids[i - 1]) + 1));
    }
}

#[test]
fn a_mistake_shows_both_sentences() {
    let mut h = Host::new();
    h.click("Start");
    answer(&mut h, false);
    assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Order)));
    let why = h.app().now().1.of.why.clone();
    assert!(h.has_id("yours") && h.shows("Your sentence:") && h.shows(&why));
    let shown = h.text();
    h.reload();
    assert_eq!(h.text(), shown);
}
