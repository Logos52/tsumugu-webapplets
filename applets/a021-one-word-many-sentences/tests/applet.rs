use a021_one_word_many_sentences::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let t = h.app().now().1;
    let i = if right { t.sense } else { (t.sense + 1) % t.senses.len() };
    h.click_id(&format!("opt-{i}"));
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            let key = (h.app().now().1.sense + 1).to_string();
            h.key(&key);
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
fn a_round_takes_all_sentences_of_two_words() {
    let mut h = Host::new();
    assert_eq!(h.app().all.len(), 40);
    h.click("Start");
    let sets: Vec<usize> = h.app().run.ids.iter().map(|id| h.app().task(id).set).collect();
    assert!(sets.len() == 10 && sets[..5].iter().all(|s| *s == sets[0]) && sets[5..].iter().all(|s| *s == sets[5]) && sets[0] != sets[5]);
}

#[test]
fn the_english_of_the_sentence_waits_for_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    let t = h.app().now().1.clone();
    assert!(!h.all_text().contains(&t.en));
    answer(&mut h, false);
    assert!(h.shows(&t.en) && h.last().correct == Some(false));
}
