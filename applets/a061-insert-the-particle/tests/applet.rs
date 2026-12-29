use a061_insert_the_particle::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::text;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn particle(h: &Host, right: bool) -> usize {
    let (item, p) = h.app().now();
    item.options.iter().position(|o| (*o == p.particle) == right).unwrap()
}
fn place(h: &Host, right: bool) -> usize {
    let p = h.app().now().1;
    (1..=p.t.len()).find(|at| p.gaps.contains(at) == right).unwrap()
}
fn answer(h: &mut Host, form: bool, at: bool) {
    let (i, at) = (particle(h, form), place(h, at));
    h.click_id(&format!("opt-{i}"));
    h.click_id(&format!("place-{at}"));
    h.click("Check");
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        match n {
            1 => answer(h, false, true),
            2 => {
                let (key, at) = ((particle(h, true) + 1).to_string(), place(h, true));
                h.click_id(&format!("place-{at}"));
                h.key(&key);
                h.key("Enter");
            }
            3 => answer(h, true, false),
            4 => answer(h, false, false),
            _ => answer(h, true, true),
        }
        h.click_id("next");
    }
    while !h.has_id("missed") {
        h.click("Practice again");
        while h.state() != "done" {
            answer(h, false, true);
            h.click_id("next");
        }
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, true, true);
        h.click_id("next");
    }
}
fn only(id: &str) -> Host {
    let all = Host::new();
    let one = all.app().pack.iter().find(|p| p.id == id).unwrap().clone();
    let mut h = Host::with(json!({ "packs": { "grammar": { "version": 1, "particles": [one] } } }));
    h.click("Start");
    h
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_sentence_can_be_answered() {
    let pack = Host::new().app().pack.clone();
    assert_eq!(pack.len(), 24);
    for p in &pack {
        for at in &p.gaps {
            let mut h = only(&p.id);
            assert_eq!(h.app().now().0.options.len(), 3, "{}", p.id);
            let i = particle(&h, true);
            h.click_id(&format!("place-{at}"));
            h.click_id(&format!("opt-{i}"));
            h.click("Check");
            assert_eq!((h.state(), h.last().correct), ("feedback", Some(true)), "{}", p.id);
            assert!(h.text().replace(char::is_whitespace, "").contains("Right"));
            assert_eq!(h.last().note("word"), Some(p.particle.as_str()));
        }
    }
}

#[test]
fn check_waits_for_the_word_and_the_place() {
    let mut h = only("particle-01");
    h.key("Enter");
    assert_eq!(h.state(), "choosing");
    h.click_id("opt-0");
    assert!(h.shows("Now press the place where it goes."));
    h.key("Enter");
    assert_eq!(h.state(), "choosing");
    h.click_id("place-3");
    h.key("Enter");
    assert_eq!(h.state(), "feedback");

    let mut h = only("particle-01");
    h.click_id("place-6");
    assert!(h.shows("Now choose which one."));
    h.click_id("place-3");
    h.key("1");
    h.key("Enter");
    assert_eq!(h.last().correct, Some(true));
}

#[test]
fn the_verdict_says_which_half_was_right() {
    for (form, at, head, error) in [
        (true, false, "Right word, wrong place", ErrorType::Order),
        (false, true, "Right place, wrong word", ErrorType::Form),
        (false, false, "Wrong word, wrong place", ErrorType::Form),
    ] {
        let mut h = only("particle-06");
        answer(&mut h, form, at);
        let why = h.app().now().1.why.clone();
        let given = h.last().note("chosen").unwrap().to_string();
        assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(error)));
        assert!(h.shows(head) && h.shows("Your sentence:") && h.shows(&why));
        assert_ne!(Some(given.as_str()), h.last().note("expected"));
        assert_eq!(h.last().note("expected"), Some("她每天認真地寫功課。"));
    }
}

#[test]
fn a_second_right_place_is_named() {
    let of = |at: usize| {
        let mut h = only("particle-14");
        let i = particle(&h, true);
        h.click_id(&format!("opt-{i}"));
        h.click_id(&format!("place-{at}"));
        h.click("Check");
        h
    };
    for at in [2, 5] {
        let h = of(at);
        assert!(h.last().correct == Some(true) && h.shows("Also right:"), "{}", h.text());
    }
    assert!(of(3).shows("Also right:"));
    assert!(!only("particle-14").shows("Also right:"));
}

#[test]
fn a_round_has_eight_sentences_with_every_particle_at_first() {
    let mut h = Host::new();
    h.click("Start");
    let first: BTreeSet<String> = h.app().run.ids.iter().cloned().collect();
    let of = |h: &Host, id: &str| h.app().pack.iter().find(|p| p.id == id).unwrap().clone();
    assert_eq!(first.len(), 8);
    assert_eq!(first.iter().map(|id| of(&h, id).particle).collect::<BTreeSet<_>>().len(), 6);
    while h.state() != "done" {
        answer(&mut h, true, true);
        h.click_id("next");
    }
    h.click("Practice again");
    assert!(h.app().run.ids.iter().all(|id| !first.contains(id)));
}

#[test]
fn a_reload_keeps_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    let at = place(&h, true);
    h.click_id(&format!("place-{at}"));
    let item = h.app().now().0.clone();
    h.reload();
    assert_eq!(h.app().now().0, &item);
    answer(&mut h, false, true);
    let shown = h.text();
    h.reload();
    assert_eq!((h.state(), h.text()), ("feedback", shown));
    let (item, p) = h.app().now();
    let (w, at) = item.given().unwrap();
    assert_eq!(h.last().note("chosen"), Some(text(&filled(p, w, at)).as_str()));
}
