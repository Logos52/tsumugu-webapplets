use a035_paragraph_ordering::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn sort(h: &mut Host, to: &[usize]) {
    for (at, i) in to.iter().enumerate() {
        h.drag(&i.to_string(), "row", at);
    }
}
fn right(h: &Host) -> Vec<usize> {
    h.app().now().1.clue.1[0].to_vec()
}
fn play(h: &mut Host) {
    h.click("Start");
    let to = right(h);
    sort(h, &to);
    h.key("Enter");
    h.click_id("next");
    h.click("Show the English");
    let mut to = right(h);
    to.swap(1, 2);
    sort(h, &to);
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
fn every_text_names_clues_that_stand_in_it() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), 7);
    for t in &h.app().all {
        let words: BTreeSet<&str> = t.p.lines.iter().flat_map(|l| l.t.iter().map(|t| t.w.as_str())).collect();
        assert!(t.clue.2.iter().all(|w| words.contains(w)), "{}: {:?}", t.p.id, t.clue.2);
    }
}

#[test]
fn an_unlucky_day_can_end_with_its_first_line() {
    let h = Host::new();
    let t = h.app().task("p07");
    let mut item = t.fresh(&mut Rng::new(3));
    for (row, ok) in [(vec![0, 1, 2, 3], true), (vec![1, 2, 3, 0], true), (vec![0, 2, 1, 3], false)] {
        item.tiles.row = row;
        assert_eq!(t.judge(&mut item).right, ok);
    }
}

#[test]
fn the_english_shows_only_when_asked_for() {
    let mut h = Host::new();
    h.click("Start");
    let en = h.app().now().1.p.lines[1].en.clone();
    assert!(!h.all_text().contains(&en));
    h.click("Show the English");
    assert!(h.shows(&en));
    h.click("Hide the English");
    assert!(!h.shows(&en));
}

#[test]
fn a_tapped_sentence_goes_where_the_next_tap_is() {
    let mut h = Host::new();
    h.click("Start");
    let row = |h: &Host| h.app().now().0.tiles.row.clone();
    let was = row(&h);
    let tap = |h: &mut Host, i: usize| h.click_id(&format!("tile-{i}"));
    tap(&mut h, was[0]);
    tap(&mut h, was[2]);
    assert_eq!(row(&h)[..3], [was[1], was[2], was[0]]);
    tap(&mut h, was[0]);
    tap(&mut h, was[1]);
    assert_eq!(row(&h), was);
}
