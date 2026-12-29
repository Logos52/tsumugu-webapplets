use a015_minimal_pair_listen::pairs::{Kind, PAIRS};
use a015_minimal_pair_listen::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let said = h.app().now().0.said;
    h.click_id(&format!("opt-{}", if right { said } else { 1 - said }));
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            h.click_id("speaker");
            h.wait(400.0);
        }
        if n == 2 {
            let key = (h.app().now().0.said + 1).to_string();
            h.key(&key);
        } else {
            answer(h, n % 4 != 0);
        }
        if n == 0 {
            h.click_id("hear-1");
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
fn every_pair_is_there_and_differs_in_what_it_says() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), PAIRS.len());
    for t in &h.app().all {
        let [a, b] = &t.words;
        assert_eq!(a.syl.len(), b.syl.len(), "{}", t.id);
        let other: Vec<_> = a.syl.iter().zip(&b.syl).filter(|(a, b)| a != b).collect();
        assert!(t.pair.words.iter().zip(&t.words).all(|(w, x)| *w == x.w) && !other.is_empty());
        for (a, b) in other {
            let (first, rest) = (a.initial() != b.initial(), a.final_() != b.final_());
            let ok = match t.pair.kind {
                Kind::Tone => a.tone != b.tone && a.base == b.base,
                Kind::First => a.tone == b.tone && first && !rest,
                Kind::Rest => a.tone == b.tone && !first && rest,
            };
            assert!(ok, "{}: {a:?} {b:?}", t.id);
        }
    }
}

#[test]
fn tones_are_asked_only_in_voices_that_say_them_clearly() {
    let h = Host::new();
    for t in h.app().all.iter().filter(|t| t.pair.kind == Kind::Tone) {
        assert!(t.voices.len() >= 3, "{}: {:?}", t.id, t.voices);
        assert!(t.voices.iter().all(|v| v != "阿迪" && v != "金多恩" && !t.pair.not_by.contains(v.as_str())), "{}", t.id);
    }
}

#[test]
fn a_round_mixes_tones_first_sounds_and_the_rest() {
    let mut h = Host::new();
    h.click("Start");
    let kinds: Vec<usize> = h.app().run.ids.iter().map(|id| h.app().task(id).kind()).collect();
    assert!((0..3).all(|k| kinds.iter().filter(|x| **x == k).count() >= 3), "{kinds:?}");
}

#[test]
fn a_mistake_plays_both_words_and_says_what_differs() {
    let mut h = Host::new();
    h.click("Start");
    let said = h.app().now().1.words[h.app().now().0.said].w.clone();
    answer(&mut h, false);
    assert!(h.shows("You heard") && h.shows(&said) && h.last().correct == Some(false));
    assert!(h.app().now().0.speaker.on && !h.app().now().1.why(h.app().now().0, false).is_empty());
}
