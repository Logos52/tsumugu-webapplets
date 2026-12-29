use a058_input_processing_choice::*;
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
fn the_reason_waits_for_the_answer() {
    let mut h = Host::new();
    assert!(h.app().all.len() >= 8);
    h.click("Start");
    let t = h.app().now().1.clone();
    let why = t.0.why("");
    assert!(!h.all_text().contains(&why));
    answer(&mut h, false);
    assert!(h.all_text().contains(&why) && h.last().correct == Some(false));
}
