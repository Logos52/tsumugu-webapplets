use a041_word_bank_sentence::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::Sentence;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn suitable() -> Vec<Sentence> {
    Host::new().app().pack.values().cloned().collect()
}
fn only(s: &Sentence) -> Host {
    let mut h = Host::with(json!({ "packs": { "sentences": { "version": 1, "sentences": [s] } } }));
    h.click("Start");
    h
}
fn find(id: &str) -> Sentence {
    suitable().into_iter().find(|s| s.id == id).unwrap()
}
fn right(s: &Sentence) -> Vec<usize> {
    (0..needed(s)).collect()
}
fn swap(s: &Sentence) -> Vec<usize> {
    let mut row = right(s);
    row[needed(s) - 1] = needed(s);
    row
}
fn mixed_up(s: &Sentence) -> Vec<usize> {
    let mut row = right(s);
    while order::is_right(s, &row) || row == right(s) {
        row.rotate_left(1);
    }
    row
}
fn tile(h: &Host, word: usize) -> usize {
    h.app().now().0.mix.iter().position(|i| *i == word).unwrap()
}
fn lay(h: &mut Host, words: &[usize]) {
    for w in words {
        let id = format!("tile-{}", tile(h, *w));
        h.click_id(&id);
    }
}
fn answer(h: &mut Host, words: impl Fn(&Sentence) -> Vec<usize>) {
    let row = words(&h.app().now().1.clone());
    lay(h, &row);
    h.key("Enter");
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let s = h.app().now().1.clone();
        match n {
            1 => {
                answer(h, swap);
                h.wait(2500.0);
                h.key("p");
                h.wait(2500.0);
                h.tap_word(&s.words()[0].w);
                h.key("Escape");
                h.click("Next");
                continue;
            }
            2 => {
                for word in right(&s).iter().rev() {
                    let payload = tile(h, *word).to_string();
                    h.drag(&payload, "row", 0);
                    h.wait(400.0);
                }
                h.key("Enter");
            }
            3 => {
                lay(h, &[1, needed(&s)]);
                h.key("Backspace");
                lay(h, &[0]);
                h.focus(&format!("tile-{}", tile(h, 0)));
                h.key("ArrowLeft");
                let payload = tile(h, 1).to_string();
                h.drag(&payload, "bank", 0);
                h.wait(400.0);
                lay(h, &right(&s)[1..]);
                lay(h, &[needed(&s) + 1]);
                h.key("Backspace");
                h.click("Check");
            }
            5 => answer(h, mixed_up),
            _ => answer(h, right),
        }
        h.key("Enter");
    }
    h.click("Practice only these 2");
    while h.state() != "done" {
        answer(h, right);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_sentence_can_be_built_and_has_words_that_do_not_belong() {
    let all = suitable();
    assert!(all.len() >= 110, "{} sentences", all.len());
    for s in &all {
        let mut h = only(s);
        let env = h.env();
        assert_eq!(h.drags().len(), needed(s) + s.extra.len(), "{}", s.id);
        assert!((2..=3).contains(&s.extra.len()), "{}", s.id);
        for w in &s.extra {
            assert!(!env.gloss(&Tok::new(w.as_str())).is_empty(), "{}: {w} has a meaning in the dictionary", s.id);
            assert!(!s.words().iter().any(|t| t.w == *w), "{}: {w} belongs to the sentence", s.id);
        }
        for o in std::iter::once(right(s)).chain(s.orders.iter().cloned()) {
            let mut h = only(s);
            answer(&mut h, |_| o.clone());
            assert_eq!((h.state(), h.last().correct), ("checked", Some(true)), "{}", s.id);
        }
        answer(&mut h, swap);
        assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Form)), "{}", s.id);
        assert!(h.shows("One word to change") && h.shows("Not needed: ") && h.shows("Missing: "), "{}", h.text());
    }
}

#[test]
fn it_can_be_checked_only_with_as_many_words_as_the_sentence_has() {
    let s = find("s043");
    let mut h = only(&s);
    let n = needed(&s);
    assert!(h.shows(&format!("0 of {n} words")));
    lay(&mut h, &right(&s)[1..]);
    assert!(h.shows(&format!("{} of {n} words", n - 1)));
    assert!(h.attr("check", "disabled").is_some(), "one word is missing");
    lay(&mut h, &[0, n]);
    assert!(h.shows("One word too many") && h.attr("check", "disabled").is_some());
    lay(&mut h, &[n + 1]);
    assert!(h.shows("2 words too many"));
    h.key("Backspace");
    h.key("Backspace");
    h.key("Enter");
    assert_eq!(h.state(), "checked");
}

#[test]
fn a_wrong_answer_says_which_words_to_change_or_what_goes_first() {
    let s = find("s001");
    let mut h = only(&s);
    answer(&mut h, |_| vec![0, 1, 4, 3]);
    assert_eq!(swapped(&s, &h.app().now().0.laid), Swapped { missing: vec!["很".into()], extra: vec!["是".into()] });
    assert!(h.shows("Not needed: 是 (") && h.shows("Missing: 很 ("), "{}", h.text());
    assert_eq!(h.text_in("yours").split_whitespace().collect::<String>(), "Yoursentence:我今天是忙。");
    assert_eq!(h.last().detail.as_ref().unwrap()["extra"], json!(["是"]));

    let s = find("s002");
    let mut h = only(&s);
    answer(&mut h, |_| vec![0, 4, 1, 2, 3]);
    assert!(h.shows("Wrong order") && h.last().error_type == Some(ErrorType::Order), "{}", h.text());
    assert!(h.shows("goes before"), "{}", h.text());
}

#[test]
fn a_round_has_8_sentences_and_starts_with_the_easy_ones() {
    let mut h = Host::new();
    h.click("Start");
    let of = |h: &Host| h.app().items.iter().map(|i| h.app().pack[&i.id].clone()).collect::<Vec<_>>();
    let first = of(&h);
    assert_eq!(first.len(), 8);
    assert!(first.iter().all(|s| s.level == 1) && first.is_sorted_by_key(needed));
    let missed = first[3].id.clone();
    while h.state() != "done" {
        if h.app().run.id() == missed {
            answer(&mut h, swap)
        } else {
            answer(&mut h, right)
        }
        h.key("Enter");
    }
    assert_eq!((h.results().len(), h.completes().len()), (8, 1));
    h.click("Practice again");
    let next = of(&h);
    assert!(next.iter().any(|s| s.id == missed), "a sentence that went badly comes back");
    assert_eq!(next.iter().filter(|s| first.iter().any(|f| f.id == s.id)).count(), 1, "the others are new");
}

#[test]
fn a_reload_keeps_the_words_that_are_laid() {
    let mut h = Host::new();
    h.click("Start");
    lay(&mut h, &[2, 0]);
    let item = h.app().now().0.clone();
    h.reload();
    assert_eq!((h.state(), h.app().now().0), ("building", &item));
}
