use a063_transformation_drill::*;
use ts_kit::build::play::{answer, every, lay, round};
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::text;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn only(id: &str) -> Host {
    let one = Host::new().app().task(id).0.0.clone();
    let mut h = Host::with(json!({ "packs": { "grammar": { "version": 1, "transforms": [one] } } }));
    h.click("Start");
    h
}
fn at(h: &Host, words: &[&str]) -> Vec<usize> {
    let all = h.app().now().1.0.goal().words();
    let mut used = vec![];
    for w in words {
        let i = (0..all.len()).find(|i| all[*i].w == *w && !used.contains(i)).unwrap_or_else(|| panic!("no tile {w}"));
        used.push(i);
    }
    used
}

#[test]
fn shared() {
    shared_checks::<App>(round);
}

#[test]
fn every_change_can_be_made() {
    every::<Change>();
    assert_eq!(Host::new().app().all.len(), 24);
}

#[test]
fn a_round_has_every_kind_of_change() {
    let mut h = Host::new();
    h.click("Start");
    let kinds: BTreeSet<usize> = h.app().run.ids.iter().map(|id| h.app().task(id).kind()).collect();
    assert_eq!((h.app().run.ids.len(), kinds.len()), (8, 5));
}

#[test]
fn another_right_sentence_counts_and_the_usual_one_is_shown() {
    let mut h = only("transform-05");
    let row = at(&h, &["這", "件", "衣服", "很", "貴", "嗎"]);
    lay(&mut h, &row);
    h.click_id("check");
    assert!(h.last().correct == Some(true) && h.shows("Also right:"), "{}", h.text());
    assert_eq!(h.last().note("chosen"), Some("這件衣服很貴嗎？"));
}

#[test]
fn a_mistake_shows_both_sentences_and_the_reason() {
    let mut h = only("transform-03");
    let row = at(&h, &["牛奶", "被", "弟弟", "喝", "完", "了"]);
    lay(&mut h, &row);
    h.click_id("check");
    let t = h.app().now().1.0.0.clone();
    assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Form)));
    assert!(h.shows("Your answer:") && h.shows(&t.why) && h.shows("Compare the two"));
    assert_eq!(h.last().note("expected"), Some(text(&t.show).as_str()));

    let mut h = only("transform-03");
    let mut row: Vec<usize> = (0..6).collect();
    row.reverse();
    lay(&mut h, &row);
    h.click_id("check");
    assert_eq!(h.last().error_type, Some(ErrorType::Order));
}

#[test]
fn a_reload_keeps_the_words_in_the_row() {
    let mut h = Host::new();
    h.click("Start");
    lay(&mut h, &[2, 0]);
    let row = h.app().now().0.row();
    h.reload();
    assert_eq!((row.len(), h.app().now().0.row()), (2, row));
    for word in [0, 2] {
        let tile = h.app().now().0.mix.iter().position(|m| *m == word).unwrap();
        h.click_id(&format!("tile-{tile}"));
    }
    answer(&mut h, true);
    let shown = h.text();
    h.reload();
    assert_eq!((h.state(), h.text()), ("checked", shown));
}
