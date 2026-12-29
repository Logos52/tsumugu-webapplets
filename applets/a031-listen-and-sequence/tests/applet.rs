use a031_listen_and_sequence::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn sort(h: &mut Host, to: &[usize]) {
    for (at, i) in to.iter().enumerate() {
        h.drag(&i.to_string(), "row", at);
    }
}
fn right(h: &Host) -> Vec<usize> {
    (0..h.app().now().1.events.len()).collect()
}
fn play(h: &mut Host) {
    h.click("Start");
    let to = right(h);
    sort(h, &to);
    h.key("Enter");
    h.click_id("hear-1");
    h.click_id("next");
    let mut to = right(h);
    to.rotate_left(1);
    sort(h, &to);
    h.click_id("part-2");
    h.click("Check");
    h.click_id("next");
    let first = h.app().now().0.tiles.row[0];
    h.focus(&format!("tile-{first}"));
    h.key("ArrowDown");
    let to = right(h);
    sort(h, &to);
    h.click("Check");
    h.click_id("next");
    h.click_id("missed");
    let to = right(h);
    sort(h, &to);
    h.click("Check");
    h.click_id("next");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_story_has_events_in_the_order_of_its_lines() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), 9);
    for t in &h.app().all {
        assert!((4..=5).contains(&t.events.len()) && t.events.windows(2).all(|e| e[0].0 <= e[1].0), "{}", t.p.id);
        let names: BTreeSet<&str> = t.events.iter().map(|e| e.1).collect();
        assert_eq!(names.len(), t.events.len());
    }
}

#[test]
fn the_events_start_out_of_order_and_something_has_to_be_moved() {
    let mut h = Host::new();
    h.click("Start");
    assert_eq!(h.attr("check", "disabled").as_deref(), Some(""));
    assert!(!h.shows(&h.app().now().1.p.title_en) && h.app().now().0.tale.speaker.on);
}

#[test]
fn one_event_out_of_place_is_one_mistake() {
    let mut h = Host::new();
    h.click("Start");
    let mut to = right(&h);
    to.rotate_left(1);
    sort(&mut h, &to);
    h.click("Check");
    assert!(
        h.last().correct == Some(false) && h.shows("One event was out of place") && h.text().matches("You put it").count() == 1,
        "{}",
        h.text()
    );
}
