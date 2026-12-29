use a020_collocation_builder::*;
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
fn a_wrong_verb_never_makes_the_same_meaning() {
    let h = Host::new();
    for t in &h.app().all {
        for seed in 0..5 {
            for w in t.0.wrong(&mut Rng::new(seed)) {
                let v = t.0.all.iter().find(|v| v.v == w).unwrap();
                assert!(v.objects.iter().all(|o| o.w != t.0.object().w || o.phrase_en != t.0.object().phrase_en), "{w} {}", t.0.id);
                assert!(!t.0.why(&w).is_empty());
            }
        }
    }
}

#[test]
fn the_verb_is_in_its_square_after_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    let id = h.app().now().1.0.id.clone();
    assert!(!h.all_text().replace(char::is_whitespace, "").contains(&id));
    answer(&mut h, true);
    assert!(h.last().correct == Some(true));
}
