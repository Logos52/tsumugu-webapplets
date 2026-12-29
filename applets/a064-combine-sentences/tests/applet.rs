use a064_combine_sentences::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn ways(t: &Join) -> Vec<(usize, usize)> {
    let (a, b) = (t.0.a.len(), t.0.b.len());
    let all = (0..a).flat_map(|i| (0..b).map(move |j| (i, j)));
    all.filter(|(i, j)| t.said(&Put { at: [Some((0, *i)), Some((1, *j))], now: 0 }).is_some()).collect()
}
fn put(h: &mut Host, i: usize, line: &str, at: usize) {
    h.click_id(&format!("opt-{i}"));
    h.click_id(&format!("place-{line}{at}"));
}
fn answer(h: &mut Host, right: bool) {
    let (i, j) = ways(h.app().now().1)[0];
    let end = h.app().now().1.0.b.iter().filter(|t| !t.is_punct()).count();
    put(h, 0, "a", i);
    put(h, 1, "b", if right { j } else { end });
    h.key("Enter");
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        match n {
            1 => answer(h, false),
            2 => {
                let (i, j) = ways(h.app().now().1)[0];
                h.drag("1", &format!("place-b{j}"), 0);
                h.drag("0", &format!("place-a{i}"), 0);
                h.click("Check");
            }
            3 => {
                put(h, 0, "b", 0);
                put(h, 1, "a", 0);
                h.click("Check");
            }
            4 => {
                put(h, 0, "a", 0);
                put(h, 1, "a", 0);
                answer(h, true);
            }
            _ => answer(h, true),
        }
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, true);
        h.click_id("next");
    }
}
fn only(id: &str) -> Host {
    let one = Host::new().app().task(id).0.clone();
    let mut h = Host::with(json!({ "packs": { "grammar": { "version": 1, "combines": [one] } } }));
    h.click("Start");
    h
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_pair_can_be_joined() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), 14);
    for t in &h.app().all {
        let ways = ways(t);
        assert!(!ways.is_empty() && ways.len() < t.0.a.len() * t.0.b.len() / 2, "{} {ways:?}", t.0.id);
    }
}

#[test]
fn the_same_subject_is_said_once() {
    for at in [0, 3] {
        let mut h = only("combine-02");
        put(&mut h, 0, "a", 3);
        put(&mut h, 1, "b", at);
        h.key("Enter");
        assert_eq!(h.last().note("chosen"), Some("這雙鞋子雖然很漂亮，但是太貴了。"), "{at}");
        assert!(!h.shows("Also right:"));
    }
    let mut h = only("combine-02");
    put(&mut h, 0, "a", 0);
    put(&mut h, 1, "b", 0);
    h.key("Enter");
    assert!(h.last().correct == Some(true) && h.shows("Also right:"), "{}", h.text());
}

#[test]
fn one_pair_needs_no_comma() {
    let mut h = only("combine-03");
    put(&mut h, 0, "a", 1);
    put(&mut h, 1, "b", 1);
    h.key("Enter");
    assert_eq!((h.last().correct, h.last().note("chosen")), (Some(true), Some("弟弟一回家就看電視。")));
}

#[test]
fn a_mistake_shows_what_was_built() {
    let mut h = only("combine-08");
    put(&mut h, 0, "b", 0);
    put(&mut h, 1, "a", 0);
    h.key("Enter");
    assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Form)));
    assert_eq!(h.last().note("chosen"), Some("但是外面很冷，雖然哥哥還是去跑步了。"));
    assert!(h.shows("Your sentence:") && h.shows("雖然 comes before the first fact"));
}
