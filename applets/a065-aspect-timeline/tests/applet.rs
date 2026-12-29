use a065_aspect_timeline::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, time: bool, form: bool) {
    let (when, marker) = (h.app().now().1.when(), h.app().now().1.marker());
    h.click_id(&format!("when-{}", if time { when } else { (when + 1) % 3 }));
    h.click_id(&format!("opt-{}", if form { marker } else { (marker + 1) % 5 }));
    h.key("Enter");
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        match n {
            1 => answer(h, false, true),
            2 => answer(h, true, false),
            3 => answer(h, false, false),
            4 => {
                let key = (h.app().now().1.marker() + 1).to_string();
                h.key(&key);
                let when = h.app().now().1.when();
                h.click_id(&format!("when-{when}"));
                h.click("Check");
            }
            _ => answer(h, true, true),
        }
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, true, true);
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn a_round_has_every_marker() {
    let mut h = Host::new();
    assert_eq!(h.app().all.len(), 14);
    h.click("Start");
    let kinds: BTreeSet<usize> = h.app().run.ids.iter().map(|id| h.app().task(id).marker()).collect();
    assert_eq!((h.app().run.ids.len(), kinds.len()), (8, 5));
}

#[test]
fn the_sentence_hides_its_marker_until_the_check() {
    let mut h = Host::new();
    h.click("Start");
    while h.state() != "done" {
        let t = h.app().now().1.0.clone();
        assert!(!h.shows(&t.en) && !h.has_id("whole") && h.has_id("plain"));
        answer(&mut h, true, true);
        assert!(h.shows(&t.en) && h.has_id("whole"));
        assert_eq!(h.last().correct, Some(true));
        h.click_id("next");
    }
}

#[test]
fn the_verdict_says_which_half_was_right() {
    for (time, form, head) in
        [(true, false, "Right time, another word"), (false, true, "Right word, another time"), (false, false, "Not quite")]
    {
        let mut h = Host::new();
        h.click("Start");
        answer(&mut h, time, form);
        assert!(h.last().correct == Some(false) && h.shows(head));
    }
}
