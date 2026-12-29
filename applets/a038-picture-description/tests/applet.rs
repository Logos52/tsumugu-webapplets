use a038_picture_description::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::text;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn model(h: &Host, n: usize) -> String {
    h.app().now().1.p.model.iter().take(n).map(|l| text(&l.t)).collect()
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let all = if n == 1 { "你好".to_string() } else { model(h, 9) };
        h.type_into("Describe the picture", &all);
        h.click_id("check");
        h.wait(300.0);
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        let all = model(h, 9);
        h.type_into("Describe the picture", &all);
        h.click_id("check");
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_model_sentences_use_every_useful_word() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), 7);
    for t in &h.app().all {
        let all: String = t.p.model.iter().map(|l| text(&l.t)).collect();
        assert_eq!(t.uses(&all).len(), t.useful.len(), "{}", t.p.id);
        assert!(t.useful.iter().all(|w| w.r.is_some()), "{}: a useful word is not in a model sentence", t.p.id);
    }
}

#[test]
fn a_useful_word_lights_up_when_it_is_used() {
    let mut h = Host::new();
    h.click("Start");
    let w = h.app().now().1.useful[0].w.clone();
    assert!(h.app().now().0.used.is_empty());
    h.type_into("Describe the picture", &w);
    assert_eq!(h.app().now().0.used, [0].into());
    let first = h.app().now().1.p.model[0].en.clone();
    assert!(!h.all_text().contains(&first), "the model waits");
    h.click_id("check");
    assert!(h.all_text().contains(&first));
}
