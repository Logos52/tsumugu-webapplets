use a060_sentence_unjumble::*;
use ts_kit::host::{TestHost, shared_checks, unrecorded};
use ts_kit::packs::{Sentence, SentencePack, text};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn suitable() -> Vec<Sentence> {
    let pack: SentencePack = Host::new().env().pack("sentences").unwrap();
    let all: Vec<Sentence> = pack.sentences.into_iter().filter(suits).collect();
    assert!(all.len() > 100, "{} sentences", all.len());
    all
}
fn only(s: &Sentence) -> Host {
    let mut h = Host::with(json!({ "packs": { "sentences": { "version": 1, "sentences": [s] } } }));
    h.click("Start");
    h
}
fn recorded(s: &Sentence) -> Vec<usize> {
    (0..s.words().len()).collect()
}
fn accepted(s: &Sentence) -> Vec<Vec<usize>> {
    std::iter::once(recorded(s)).chain(s.orders.iter().cloned()).collect()
}
fn words(s: &Sentence, order: &[usize]) -> String {
    order.iter().map(|i| s.words()[*i].w.as_str()).collect()
}
fn place(order: &[usize], word: usize) -> usize {
    order.iter().position(|i| *i == word).unwrap()
}
fn wrong(s: &Sentence) -> Vec<usize> {
    let mut order = recorded(s);
    let at = order.iter().position(|i| matches!(s.words()[*i].r, Some(Role::Time | Role::Place)));
    match at {
        Some(at) => order[at..].rotate_left(1),
        None => order.reverse(),
    }
    order
}

fn tile(h: &Host, word: usize) -> usize {
    place(&h.app().now().0.mix, word)
}
fn lay(h: &mut Host, order: &[usize]) {
    for word in order {
        let id = format!("tile-{}", tile(h, *word));
        h.click_id(&id);
    }
}
fn squeezed(s: &str) -> String {
    s.split_whitespace().collect()
}
fn answer(h: &mut Host, right: bool) {
    let s = h.app().now().1.clone();
    lay(h, &if right { recorded(&s) } else { wrong(&s) });
    h.key("Enter");
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let s = h.app().now().1.clone();
        let order = recorded(&s);
        match n {
            0 => {
                lay(h, &order);
                h.click("Check");
                h.wait(2500.0);
                h.click("Play the sentence");
                h.wait(500.0);
                h.click("Next");
            }
            1 => {
                answer(h, false);
                h.wait(2500.0);
                h.key("p");
                h.wait(2500.0);
                h.tap_word(&s.words()[0].w);
                h.key("Escape");
                h.click("Next");
            }
            2 => {
                for word in order.iter().rev() {
                    let payload = tile(h, *word).to_string();
                    h.drag(&payload, "row", 0);
                    h.wait(400.0);
                }
                h.key("Enter");
                h.key("Enter");
            }
            3 => {
                lay(h, &[1, 0]);
                h.key("Backspace");
                lay(h, &[1, 2]);
                let payload = tile(h, 2).to_string();
                h.drag(&payload, "bank", 0);
                h.wait(400.0);
                lay(h, &[1, 0]);
                h.focus(&format!("tile-{}", tile(h, 0)));
                h.key("ArrowLeft");
                lay(h, &order[2..]);
                h.click("Check");
                h.key("Enter");
            }
            5 | 7 => {
                for word in wrong(&s) {
                    let key = tile(h, word) + 1;
                    if key < 10 { h.key(&key.to_string()) } else { lay(h, &[word]) }
                }
                h.key("Enter");
                h.wait(2500.0);
                h.key("Enter");
            }
            _ => {
                answer(h, true);
                h.key("Enter");
            }
        }
    }
    h.click("Practise the 3 you missed");
    while h.state() != "done" {
        answer(h, true);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn tiles_are_segmented_words() {
    for s in suitable() {
        let h = only(&s);
        let env = h.env();
        let mut tiles: Vec<String> = h.drags().iter().map(|i| h.text_in(&format!("tile-{i}"))).collect();
        let mut words: Vec<String> = s.words().iter().map(|t| t.w.clone()).collect();
        tiles.sort();
        words.sort();
        assert_eq!(tiles, words, "{}", s.id);
        for t in s.words() {
            assert!(env.lex.get(&t.w).is_some(), "{}: {} is a word of the dictionary", s.id, t.w);
            assert_eq!(env.lex.syllables(t).len(), t.w.chars().count(), "{}: every character of {} has a reading", s.id, t.w);
        }
        assert!(h.text_in("row").ends_with(&s.t.last().unwrap().w), "{}: {}", s.id, h.text_in("row"));
    }
}

#[test]
fn time_and_place_before_the_verb_are_checked() {
    let mut refused = [0, 0];
    for s in suitable() {
        let (words, orders) = (s.words(), accepted(&s));
        for (word, t) in words.iter().enumerate() {
            let Some(role @ (Role::Time | Role::Place)) = t.r else { continue };
            let follows = |v: &usize| words[*v].r == Some(Role::Verb) && orders.iter().all(|o| place(o, word) < place(o, *v));
            let Some(verb) = (0..words.len()).find(follows) else { continue };
            let mut late: Vec<usize> = recorded(&s);
            late.remove(word);
            late.insert(place(&late, verb) + 1, word);

            let mut h = only(&s);
            lay(&mut h, &late);
            h.click("Check");
            let (r, rule) = (h.last().clone(), role.label());
            assert_eq!((r.correct, r.error_type, r.note("rule")), (Some(false), Some(ErrorType::Order), Some(rule)), "{}", s.id);
            let reason = format!("The {rule} goes before the verb: {} before {}.", t.w, words[verb].w);
            assert!(squeezed(&h.text()).contains(&squeezed(&reason)), "{}: {reason} is not in {}", s.id, h.text());
            refused[usize::from(role == Role::Place)] += 1;
        }
    }
    assert!(refused[0] > 50 && refused[1] > 40, "{refused:?}");
}

#[test]
fn every_valid_order_listed_in_the_item_is_accepted() {
    let mut laid = 0;
    for s in suitable() {
        let mut h = only(&s);
        for order in accepted(&s) {
            lay(&mut h, &order);
            h.click("Check");
            assert_eq!(h.last().correct, Some(true), "{}: {}", s.id, words(&s, &order));
            assert!(h.shows("Right") && !h.shows("Wrong order"));
            assert_eq!(h.last().note("chosen"), h.last().note("expected"));
            h.key("Enter");
            h.click("Practise again");
            laid += 1;
        }
    }
    assert!(laid > 280, "{laid}");
}
