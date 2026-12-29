use a057_spot_the_pattern::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) -> usize {
    let (offer, t) = h.app().now();
    let good = t.0.right();
    let i = offer.of.iter().position(|o| (*o == good) == right).unwrap();
    h.click_id(&format!("opt-{i}"));
    i
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            let (offer, t) = h.app().now();
            let good = t.0.right();
            let key = offer.of.iter().position(|o| *o == good).unwrap() + 1;
            h.key(&key.to_string());
        } else {
            answer(h, n % 4 != 2);
        }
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
fn a_rule_is_picked_from_three() {
    let mut h = Host::new();
    h.click("Start");
    let (offer, t) = h.app().now();
    assert!(offer.of.len() == 3 && t.0.0.rule.starts_with(t.0.rule().trim_end_matches('.')));
    let frame = t.0.0.frame.clone();
    assert!(!h.all_text().contains(&frame));
    answer(&mut h, false);
    assert!(h.all_text().contains(&frame));
}
