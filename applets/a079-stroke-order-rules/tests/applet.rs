use a079_stroke_order_rules::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn to_questions(h: &mut Host) {
    h.click("Start");
    while h.state() == "rule" {
        h.settle(30_000.0);
        h.key("Enter");
    }
}
fn answer(h: &mut Host, right: bool) {
    let (rule, _) = h.app().read(h.app().run.id()).unwrap();
    let set = SETS[h.app().set].1;
    let r = if right { rule } else { *set.iter().find(|r| **r != rule).unwrap() };
    let title = h.app().rules[r].title.clone();
    h.click(&title);
}

fn play(h: &mut Host) {
    to_questions(h);
    for n in 0..h.app().run.ids.len() {
        answer(h, n != 1);
        h.settle(20_000.0);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn all_ten_rules_are_in_the_sets_and_each_set_has_no_rule_twice() {
    let h = Host::new();
    let all: BTreeSet<usize> = SETS.iter().flat_map(|(_, s)| *s).collect();
    assert_eq!(all, (0..10).collect());
    assert_eq!(h.app().rules.len(), 10);
    for (name, s) in SETS {
        assert_eq!(s.iter().collect::<BTreeSet<_>>().len(), 3, "{name}");
    }
}

#[test]
fn the_first_card_is_about_components_and_the_pictures_follow_each_other() {
    let mut h = Host::new();
    h.click("Start");
    assert!(h.text().contains("One component at a time"), "{}", h.text());
    assert_eq!((h.app().shows.len(), h.app().now), (3, 0));
    assert!(h.app().shows[0].player.playing);
    h.settle(30_000.0);
    assert_eq!(h.app().now, 2, "the next picture starts by itself");
    assert!(h.app().shows.iter().all(|s| s.over()));
    h.click("Watch 好");
    assert!(h.app().now == 0 && h.app().shows[0].player.playing);
    h.key("Escape");
    h.click("Next rule");
    assert!(h.text().contains("Horizontal before vertical"), "{}", h.text());
    assert!(h.results().is_empty());
}

#[test]
fn the_blue_strokes_are_written_after_the_answer() {
    let mut h = Host::new();
    to_questions(&mut h);
    assert_eq!(h.app().run.ids.len(), 6);
    let note = h.app().read(h.app().run.id()).unwrap().1.note.clone();
    assert!(!h.text().contains(&note));
    answer(&mut h, false);
    assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Order)));
    assert!(h.app().shows[0].player.playing);
    h.settle(20_000.0);
    assert!(h.app().shows[0].over());
    h.key("Enter");
    answer(&mut h, true);
    assert_eq!(h.last().correct, Some(true));
}

#[test]
fn a_set_can_be_chosen_and_the_next_one_comes_by_itself() {
    let mut h = Host::new();
    assert_eq!(h.app().chosen, 0);
    play(&mut h);
    assert_eq!((h.state(), h.app().set, h.app().chosen), ("done", 0, 1));
    h.click("Practice only this one");
    assert_eq!((h.app().run.ids.len(), h.app().set), (1, 0), "the question comes back with its own three rules");
    answer(&mut h, true);
    h.key("Enter");
    h.click("Dots");
    h.click("Practice again");
    assert!(h.app().run.ids.iter().any(|i| i.starts_with("dots-last")), "{:?}", h.app().run.ids);
}
