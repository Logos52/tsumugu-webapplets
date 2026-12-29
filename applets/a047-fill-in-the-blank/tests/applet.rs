use a047_fill_in_the_blank::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let n = h.app().now().1.gaps.len();
    for g in 0..n {
        let word = if right || g > 1 { g } else { 1 - g };
        h.click_id(&format!("gap-{g}"));
        h.click_id(&format!("word-{word}"));
    }
    h.key("Enter");
}
fn play(h: &mut Host) {
    h.click("Start");
    answer(h, false);
    h.click_id("next");
    for g in (0..6).rev() {
        h.drag(&g.to_string(), &format!("gap-{g}"), 0);
    }
    h.click("Check");
    h.click_id("next");
    h.click_id("word-7");
    h.click_id("gap-0");
    answer(h, true);
    h.click_id("next");
    h.click_id("missed");
    answer(h, true);
    h.click_id("next");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_text_has_six_gaps_and_two_words_too_many() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), 10);
    for t in &h.app().all {
        assert_eq!((t.gaps.len(), t.words.len()), (6, 8), "{}", t.p.id);
        let words: BTreeSet<&str> = t.words.iter().map(|w| w.w.as_str()).collect();
        assert_eq!(words.len(), 8, "{}", t.p.id);
        assert!(t.gaps.windows(2).all(|g| g[0] < g[1]), "{}", t.p.id);
    }
}

#[test]
fn a_mistake_names_both_words() {
    let mut h = Host::new();
    h.click("Start");
    let words = h.app().now().1.words.clone();
    answer(&mut h, false);
    assert!(h.last().correct == Some(false) && h.shows("4 of 6 are right"));
    assert!(h.shows("You put") && h.shows(&words[0].w) && h.shows(&words[1].w), "{}", h.text());
}
