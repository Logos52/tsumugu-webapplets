use a060_sentence_unjumble::*;
use ts_kit::host::{TestHost, shared_checks, unrecorded};
use ts_kit::packs::{Sentence, SentencePack};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn suitable() -> Vec<Sentence> {
    let h = Host::new();
    let pack: SentencePack = h.env().pack("sentences").unwrap();
    let one_clause = |s: &Sentence| s.t.iter().position(Tok::is_punct) == Some(s.t.len() - 1);
    let all: Vec<Sentence> = pack.sentences.into_iter().filter(|s| one_clause(s) && (4..=10).contains(&s.words().len())).collect();
    assert_eq!(h.app().pack.values().map(|s| &s.id).collect::<BTreeSet<_>>(), all.iter().map(|s| &s.id).collect());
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
    let mut late = recorded(s);
    if let Some(at) = late.iter().position(|i| matches!(s.words()[*i].r, Some(Role::Time | Role::Place))) {
        late[at..].rotate_left(1);
    }
    let back: Vec<usize> = recorded(s).into_iter().rev().collect();
    [late, back].into_iter().find(|o| !order::is_right(s, o)).unwrap()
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
        let words = s.words();
        for (word, t) in words.iter().enumerate() {
            let Some(role @ (Role::Time | Role::Place)) = t.r else { continue };
            let Some(verb) = (word..words.len()).find(|v| words[*v].r == Some(Role::Verb)) else { continue };
            let mut late = recorded(&s);
            late[word..=verb].rotate_left(1);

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

#[test]
fn a_wrong_order_moves_the_tiles_into_the_nearest_right_order() {
    let mut named = 0;
    for s in suitable() {
        let (mut h, laid, words_of) = (only(&s), wrong(&s), s.words());
        lay(&mut h, &laid);
        h.click("Check");
        let near = order::nearest(&s, &laid);
        assert!(order::is_right(&s, &near) && h.app().now().0.row() == near, "{}", s.id);

        let before = |t: &Tok| matches!(t.r, Some(Role::Time | Role::Place | Role::Manner));
        let explained = words_of.iter().any(|t| before(t));
        let mut row = String::new();
        for word in &near {
            let t = words_of[*word];
            row += &t.w;
            if explained && (before(t) || t.r == Some(Role::Verb)) {
                row += t.r.unwrap().label();
                let name = h.attr(&format!("tile-{}", tile(&h, *word)), "aria-label").unwrap();
                assert!(name.starts_with(&format!("{}, {}", t.w, t.r.unwrap().label())), "{name}");
                named += 1;
            }
        }
        let end = &s.t.last().unwrap().w;
        assert_eq!(squeezed(&h.text_in("row")), row + end, "{}", s.id);
        assert_eq!(squeezed(&h.text_in("yours")), format!("Yourorder:{}{end}", words(&s, &laid)), "{}", s.id);

        let spoken = h.env().say(Voice::default(), &s).is_some();
        assert_eq!(h.shows("Also right:"), spoken && words(&s, &near) != words(&s, &recorded(&s)), "{}", s.id);
        match order::why(&s, &laid) {
            Some(why) => assert!(squeezed(&h.text()).contains(&squeezed(&why.text)), "{}", s.id),
            None => assert!(h.shows("Compare it with the right order."), "{}", s.id),
        }
    }
    assert!(named > 200, "{named}");
}

#[test]
fn a_right_order_shows_another_one_when_the_sentence_has_it() {
    let mut shown = 0;
    for s in suitable() {
        let all = accepted(&s);
        for order in &all {
            let mut h = only(&s);
            lay(&mut h, order);
            h.click("Check");
            let end = &s.t.last().unwrap().w;
            let other: Vec<String> = all.iter().map(|o| words(&s, o)).filter(|w| *w != words(&s, order)).collect();
            match squeezed(&h.text()).split_once("Alsoright:") {
                Some((_, rest)) => assert!(other.iter().any(|w| rest.starts_with(&format!("{w}{end}"))), "{}: {rest}", s.id),
                None => assert!(other.is_empty(), "{}", s.id),
            }
            shown += usize::from(!other.is_empty());
        }
    }
    assert!(shown > 200, "{shown}");
}

#[test]
fn a_round_has_8_sentences_from_easy_to_hard_and_half_have_a_time_or_a_place() {
    for seed in 0..60 {
        let mut h = Host::with(json!({ "seed": seed }));
        h.click("Start");
        let a = h.app();
        let round: Vec<&Sentence> = a.items.iter().map(|i| &a.pack[&i.id]).collect();
        assert_eq!((round.len(), a.items.iter().map(|i| &i.id).collect::<BTreeSet<_>>().len()), (8, 8));
        assert!(round.windows(2).all(|p| (p[0].level, p[0].words().len()) <= (p[1].level, p[1].words().len())), "seed {seed}");
        let marks = |s: &Sentence| s.t.iter().filter(|t| t.is_punct()).count();
        assert!(round.iter().all(|s| marks(s) == 1 && (4..=10).contains(&s.words().len())), "seed {seed}");
        let early = |s: &Sentence| s.words().iter().any(|t| matches!(t.r, Some(Role::Time | Role::Place)));
        assert!(round.iter().filter(|s| early(s)).count() >= 4, "seed {seed}");
    }
}

#[test]
fn sentences_that_went_badly_come_back_first() {
    for seed in 0..12 {
        let mut h = Host::with(json!({ "seed": seed }));
        h.click("Start");
        let ids = |h: &Host| h.app().run.ids.iter().cloned().collect::<BTreeSet<String>>();
        let (first, mut missed) = (ids(&h), BTreeSet::new());
        for n in 0..8 {
            if n % 3 == 0 {
                missed.insert(h.app().run.id().to_string());
            }
            answer(&mut h, n % 3 != 0);
            h.key("Enter");
        }
        h.click("Practise again");
        assert_eq!(ids(&h).intersection(&first).cloned().collect::<BTreeSet<_>>(), missed, "seed {seed}");
    }
}

#[test]
fn only_the_missed_sentences_are_practised_again() {
    let mut h = Host::new();
    h.click("Start");
    let mut missed = vec![];
    for n in 0..8 {
        if n % 3 == 0 {
            missed.push(h.app().run.id().to_string());
        }
        answer(&mut h, n % 3 != 0);
        h.key("Enter");
    }
    h.reload();
    h.click("Practise the 3 you missed");
    assert_eq!(h.app().run.ids, missed);
    assert!(h.app().items.iter().all(|i| i.tiles.row.is_empty() && i.laid.is_empty()));
    while h.state() != "done" {
        answer(&mut h, true);
        h.key("Enter");
    }
    assert!(!h.played.is_empty() && h.not_preloaded.is_empty(), "{:?}", h.not_preloaded);
}

#[test]
fn each_sentence_gives_one_result() {
    let mut h = Host::new();
    h.click("Start");
    for n in 0..8 {
        let s = h.app().now().1.clone();
        let (right, end) = (n % 2 == 0, &s.t.last().unwrap().w);
        let laid = if right { recorded(&s) } else { wrong(&s) };
        lay(&mut h, &laid);
        assert_eq!(h.focused(), Some("check"));
        h.key("Enter");
        let r = h.last().clone();
        assert_eq!((h.results().len(), r.item_id.as_str(), r.note("sentence")), (n + 1, s.id.as_str(), Some(s.id.as_str())));
        assert_eq!((r.correct, r.error_type), (Some(right), (!right).then_some(ErrorType::Order)));
        assert_eq!(r.skill(), Some(Skill::Grammar));
        let written = |order: &[usize]| format!("{}{end}", words(&s, order));
        assert_eq!(r.note("chosen"), Some(written(&laid).as_str()));
        assert_eq!(r.note("expected"), Some(written(&order::nearest(&s, &laid)).as_str()));
        assert_eq!(r.note("rule"), order::why(&s, &laid).and_then(|w| w.rule).map(Role::label));
        h.key("Enter");
    }
    assert_eq!((h.state(), h.completes().len()), ("done", 1));
}

#[test]
fn the_page_does_not_give_the_order_away() {
    for s in suitable() {
        let h = only(&s);
        let places: Vec<String> = (0..s.words().len()).map(|i| i.to_string()).collect();
        assert_eq!(h.drags(), places, "{}", s.id);
        assert!(!order::is_right(&s, &h.app().now().0.mix), "{}", s.id);
        assert!(!h.has_id("play") && !h.all_text().contains(&words(&s, &recorded(&s))), "{}", s.id);
    }
}

#[test]
fn a_recorded_sentence_is_heard_after_the_answer() {
    let mut heard = 0;
    for s in suitable() {
        let mut h = only(&s);
        lay(&mut h, &recorded(&s));
        assert!(h.played.is_empty(), "{}", s.id);
        h.click("Check");
        let Some(clip) = h.env().say(Voice::default(), &s) else {
            assert!(h.played.is_empty() && !h.has_id("play"), "{}", s.id);
            continue;
        };
        assert_eq!(h.played, [Play::one(clip.clone()).after_the_answer()], "{}", s.id);
        h.settle(9000.0);
        h.click("Play the sentence");
        assert_eq!(h.played[1..], [Play::one(clip)], "{}", s.id);
        assert!(h.not_preloaded.is_empty(), "{}", s.id);
        heard += 1;
    }
    assert!(heard > 90, "{heard}");
}

#[test]
fn without_recordings_nothing_speaks_of_sound() {
    let mut h = Host::with(unrecorded());
    h.click("Start");
    while h.state() != "done" {
        let (n, en) = (h.app().run.at(), h.app().now().1.en.to_lowercase());
        answer(&mut h, n % 2 == 0);
        let shown = h.text().to_lowercase().replace(&en, "");
        assert!(["play", "sound", "record", "listen", "hear"].iter().all(|w| !shown.contains(w)), "{shown}");
        assert!(!h.has_id("play"));
        h.key("Enter");
    }
    assert!(h.played.is_empty());
}

#[test]
fn a_pack_without_a_suitable_sentence_is_an_error() {
    let h = Host::with(json!({ "packs": { "sentences": { "version": 1, "sentences": [] } } }));
    assert_eq!(h.state(), "error");
    assert_eq!(h.errors()[0].code, ErrorCode::MissingPack);
}

#[test]
fn a_sentence_without_a_wrong_order_does_not_stop_the_applet() {
    let mut s = suitable().remove(0);
    let (first, n) = (s.t[0].clone(), s.words().len());
    s.t[..n].fill(first);
    assert_eq!(only(&s).state(), "ordering");
}
