use a021_one_word_many_sentences::*;
use std::collections::{BTreeMap, BTreeSet};
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::SentencePack;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn sense(h: &Host) -> usize {
    let (set, k) = h.app().here().unwrap();
    set.uses[k].sense
}
fn others(h: &Host) -> usize {
    h.app().here().unwrap().0.senses.len()
}
/// Goes on from the feedback, past the page that shows the whole word.
fn go_on(h: &mut Host) {
    h.key("Enter");
    if h.app().whole {
        h.key("Enter");
    }
}

/// Answers with the number keys and the mouse, every third sentence wrongly.
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let a = sense(h);
        if n == 1 {
            h.click("Play the sentence");
            h.settle(9000.0);
        }
        match n % 3 {
            0 => h.key(&(a + 1).to_string()),
            1 => h.click_id(&format!("sense-{a}")),
            _ => h.click_id(&format!("sense-{}", (a + 1) % others(h))),
        }
        h.wait(300.0);
        go_on(h);
        h.wait(200.0);
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// Every word of the pack has three to five sentences with one meaning each, and a round
/// shows all sentences of its words.
#[test]
fn each_word_shows_3_to_5_sentences_with_one_meaning_each() {
    let pack: SentencePack = Host::new().env().pack("sentences").unwrap();
    assert!(!pack.senses.is_empty());
    for s in &pack.senses {
        assert!((3..=5).contains(&s.uses.len()), "{}", s.w);
        for u in &s.uses {
            assert!(u.sense < s.senses.len());
            assert_eq!(u.t.iter().filter(|t| t.w == s.w).count(), 1, "{} stands once in {}", s.w, u.en);
        }
        assert!(s.uses.iter().map(|u| u.sense).collect::<BTreeSet<_>>().len() > 1, "{} has several meanings", s.w);
    }

    // Rounds until every word of the pack was on the screen.
    let mut h = Host::new();
    let mut shown: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for _ in 0..pack.senses.len() {
        h.key("Enter");
        for _ in 0..h.app().run.ids.len() {
            let (set, k) = h.app().here().map(|(s, k)| (s.clone(), k)).unwrap();
            let marked = h.text_in("reading");
            assert!(ts_kit::packs::strip(&marked).starts_with(&ts_kit::packs::bare(&set.uses[k].t)), "{marked}");
            h.click_id(&format!("sense-{}", set.uses[k].sense));
            h.key("Enter");
            if h.app().whole {
                // The whole entry: all sentences of the word, each under one meaning.
                let text = ts_kit::packs::strip(&h.text());
                for u in &set.uses {
                    assert_eq!(text.matches(&ts_kit::packs::bare(&u.t)).count(), 1, "{}", u.en);
                    shown.entry(set.w.clone()).or_default().insert(u.en.clone());
                }
                h.key("Enter");
            }
        }
        assert_eq!(h.state(), "done");
    }
    assert_eq!(shown.len(), pack.senses.len(), "{:?}", shown.keys());
    for s in &pack.senses {
        assert_eq!(shown[&s.w].len(), s.uses.len(), "{}", s.w);
    }
}

#[test]
fn each_sentence_has_its_own_choice_and_feedback() {
    let mut h = Host::new();
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let (set, k) = h.app().here().map(|(s, k)| (s.clone(), k)).unwrap();
        let u = &set.uses[k];
        assert_eq!(h.state(), "choosing");
        assert!(!h.shows(&u.en) && !h.shows(&u.why), "the result comes after the choice");
        assert_eq!(h.controls().iter().filter(|c| set.senses.contains(c)).count(), set.senses.len());
        let pick = if n % 2 == 0 { u.sense } else { (u.sense + 1) % set.senses.len() };
        h.click_id(&format!("sense-{pick}"));
        assert_eq!(h.state(), "feedback");
        assert!(h.shows(&u.en) && h.shows(&u.why), "{}", h.text());
        assert_eq!(h.results().len(), n + 1, "one result for each sentence");
        assert_eq!(h.last().correct, Some(n % 2 == 0));
        assert_eq!(h.last().item_id, name(&set.w, k));
        assert!(!h.controls().iter().any(|c| set.senses.contains(c)), "the choice is made");
        if n % 2 == 1 {
            assert!(h.shows(&format!("Here it means: {}", set.senses[u.sense])));
            assert_eq!(h.last().detail.as_ref().unwrap()["chosen"], set.senses[pick].as_str());
        }
        go_on(&mut h);
    }
    assert_eq!(h.state(), "done");
}

/// For every word of the pack: the choices are the pack's own meanings, all of them, in its
/// order, and nothing else.
#[test]
fn meanings_come_only_from_the_pack() {
    let pack: SentencePack = Host::new().env().pack("sentences").unwrap();
    let mut seen = BTreeSet::new();
    let mut h = Host::new();
    for _ in 0..pack.senses.len() {
        h.key("Enter");
        for _ in 0..h.app().run.ids.len() {
            let w = h.app().here().unwrap().0.w.clone();
            let set = pack.senses.iter().find(|s| s.w == w).unwrap();
            let names: Vec<String> = (0..set.senses.len()).map(|i| h.attr(&format!("sense-{i}"), "aria-label").unwrap()).collect();
            assert_eq!(names, set.senses);
            assert!(!h.has_id(&format!("sense-{}", set.senses.len())));
            seen.insert(w);
            h.key(&(sense(&h) + 1).to_string());
            go_on(&mut h);
        }
    }
    assert_eq!(seen.len(), pack.senses.len());
}

/// In the pack the first sentence has the first meaning, and so on. On the screen it must not.
#[test]
fn the_order_does_not_give_the_answer_away() {
    let mut h = Host::new();
    let mut straight = 0;
    for _ in 0..6 {
        h.key("Enter");
        let ks: Vec<usize> = h.app().run.ids.iter().map(|id| id.rsplit_once('-').unwrap().1.parse().unwrap()).collect();
        straight += usize::from(ks.windows(2).all(|w| w[1] == w[0] + 1 || w[1] == 0));
        for _ in 0..ks.len() {
            h.key("1");
            go_on(&mut h);
        }
    }
    assert!(straight < 2);
}

#[test]
fn a_reload_keeps_the_sentences_under_their_meanings() {
    let mut h = Host::new();
    h.click("Start");
    let a = sense(&h);
    h.click_id(&format!("sense-{a}"));
    h.reload();
    assert_eq!(h.state(), "feedback");
    h.key("Enter");
    let text = h.text();
    h.reload();
    assert_eq!((h.state(), h.text()), ("choosing", text));
    while !h.app().whole {
        h.key("1");
        h.key("Enter");
    }
    let text = h.text();
    h.reload();
    assert!(h.app().whole);
    assert_eq!(h.text(), text);
}

#[test]
fn a_word_that_went_badly_comes_back() {
    let mut h = Host::new();
    h.click("Start");
    let w = h.app().here().unwrap().0.w.clone();
    for _ in 0..h.app().run.ids.len() {
        let a = sense(&h);
        let i = if h.app().here().unwrap().0.w == w { (a + 1) % others(&h) } else { a };
        h.click_id(&format!("sense-{i}"));
        go_on(&mut h);
    }
    assert!(h.shows("Read these again"));
    h.key("Enter");
    assert!(h.app().run.ids.iter().any(|id| id.starts_with(&w)));
}
