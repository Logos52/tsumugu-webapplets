use a106_look_alike_discriminator::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let item = h.app().item();
    let i = (0..item.of.len()).find(|i| (item.of[*i] == item.c) == right).unwrap();
    h.click_id(&format!("opt-{i}"));
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        match n {
            1 | 4 => answer(h, false),
            2 => h.key("1"),
            _ => answer(h, true),
        }
        h.key("Enter");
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
fn every_character_has_strokes_and_the_place_to_look_at() {
    let h = Host::new();
    let all: Vec<String> = h.app().sets.iter().flat_map(|s| s.members.iter().map(|m| m.c.clone())).collect();
    assert_eq!(all.len(), LOOK.len());
    for s in &h.app().sets {
        let mut some = false;
        for m in &s.members {
            let (_, at) = LOOK.iter().find(|(c, _)| *c == m.c).unwrap_or_else(|| panic!("{} has no place to look at", m.c));
            let g = ts_kit::pad::from_files(&m.c).unwrap();
            assert!(at.iter().all(|i| *i < g.count()), "{}", m.c);
            some |= !at.is_empty();
            assert!(at.is_empty() == m.tip.contains("There is none"), "{}: {}", m.c, m.tip);
        }
        assert!(some);
    }
}

#[test]
fn after_a_wrong_answer_every_character_of_the_set_is_explained() {
    let mut h = Host::new();
    h.click("Start");
    answer(&mut h, false);
    assert_eq!((h.state(), h.last().correct, h.last().error_type), ("feedback", Some(false), Some(ErrorType::Form)));
    for c in h.app().item().of.clone() {
        let tip = h.app().member(&c).unwrap().tip.clone();
        assert!(h.all_text().contains(&tip), "{c}: {tip} in {}", h.all_text());
    }
}

#[test]
fn a_set_comes_once_in_a_round_and_a_missed_one_comes_back() {
    let mut h = Host::new();
    h.click("Start");
    let ids = h.app().run.ids.clone();
    let set = |h: &Host, c: &str| h.app().sets.iter().position(|s| s.members.iter().any(|m| m.c == c)).unwrap();
    let sets: BTreeSet<usize> = ids.iter().map(|c| set(&h, c)).collect();
    assert_eq!((ids.len(), sets.len()), (10, 10));
    answer(&mut h, false);
    h.key("Enter");
    while h.state() != "done" {
        answer(&mut h, true);
        h.key("Enter");
    }
    h.click("Practice again");
    assert!(h.app().run.ids.contains(&ids[0]), "{ids:?} {:?}", h.app().run.ids);
}
