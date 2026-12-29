use a044_substitution_drill::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn choice(h: &Host, right: bool) -> String {
    let (item, t) = h.app().now();
    let n = if t.places() { t.of.t.iter().filter(|t| !t.is_punct()).count() } else { item.options.len() };
    let i = (0..n).find(|i| t.is_right(&Item { chosen: Some(*i), ..item.clone() }) == right).unwrap();
    if t.places() { format!("word-{i}") } else { format!("opt-{i}") }
}
fn answer(h: &mut Host, right: bool) {
    let id = choice(h, right);
    h.click_id(&id);
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        match n {
            0 => {
                let id = choice(h, true);
                h.drag("new", &id, 0);
            }
            1 | 8 => answer(h, false),
            3 => {
                let at = choice(h, true).strip_prefix("opt-").unwrap().parse::<usize>().unwrap();
                h.key(&(at + 1).to_string());
            }
            _ => answer(h, true),
        }
        h.key("Enter");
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
fn every_set_starts_with_the_place_and_goes_on_with_meanings() {
    let mut h = Host::new();
    assert_eq!(h.app().all.iter().map(|t| t.set).collect::<BTreeSet<_>>().len(), 14);
    h.click("Start");
    assert_eq!(h.app().run.ids.len(), 12);
    while h.state() != "done" {
        let t = h.app().now().1.clone();
        assert_eq!(t.places(), h.has_id(&format!("word-{}", t.of.slot)), "{}", t.id);
        assert_eq!(h.app().now().0.options.len(), if t.places() { 0 } else { 4 }, "{}", t.id);
        answer(&mut h, true);
        assert_eq!((h.state(), h.last().correct), ("checked", Some(true)));
        h.click_id("next");
    }
}

#[test]
fn a_mistake_says_what_it_would_mean() {
    let mut h = Host::new();
    h.click("Start");
    answer(&mut h, false);
    assert!(h.shows("takes the place of"));
    h.click_id("next");
    answer(&mut h, false);
    let (item, t) = h.app().now();
    let of = item.options[item.chosen.unwrap()];
    let en = if of == 0 { &t.of.en } else { &t.of.cues[of - 1].en };
    assert!(h.shows(&format!("With your word it says: {en}")), "{}", h.text());
    assert_eq!(h.last().error_type, Some(ErrorType::Meaning));
}
