use a026_boss_review::ask::{Question, other_tones, wrong_measures};
use a026_boss_review::set::{Kind, can_ask, subject};
use a026_boss_review::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::ClassifierPack;
use ts_kit::prelude::*;
use ts_kit::sched::fsrs::State;

type Host = TestHost<App>;
const DAY: f64 = 86_400_000.0;

/// Puts a review into the schedule, as another applet would. It was last practised three
/// days before it falls due.
fn schedule(h: &Host, w: &str, what: Recall, due: f64) {
    h.store().set_review(
        &what.key(w),
        review::Card { state: State::Review, due, last: due - 3.0 * DAY, stability: 3.0, difficulty: 5.0, reps: 2, ..Default::default() },
    );
}
fn answer(h: &mut Host, right: bool) {
    let q = &h.app().q;
    let i = if right { q.right } else { (q.right + 1) % q.answers.len() };
    h.click_id(&format!("opt-{i}"));
    assert_eq!(h.state(), "feedback");
}
/// Answers everything. `miss` says which questions go wrong, by their place in the level.
fn finish(h: &mut Host, miss: impl Fn(usize) -> bool) {
    let mut n = 0;
    while h.state() != "done" {
        answer(h, !miss(n));
        h.key("Enter");
        n += 1;
    }
}
fn kinds(keys: &[String]) -> BTreeSet<Kind> {
    keys.iter().filter_map(|k| Kind::of(Recall::read(k)?.1)).collect()
}
fn cells_left(h: &Host) -> usize {
    h.app().order.len() - h.app().lost()
}

fn play(h: &mut Host) {
    h.click("Start");
    let mut n = 0;
    while h.state() != "done" {
        let right = n != 1 && n != 4;
        if n == 2 {
            let i = h.app().q.right + 1;
            h.key(&i.to_string());
        } else {
            answer(h, right);
        }
        h.wait(1000.0);
        if n == 0 {
            h.click("Play the word");
            h.wait(1000.0);
            h.key("p");
            h.wait(1000.0);
            let (w, _) = h.app().now(&h.env(), &h.store()).unwrap();
            h.tap_word(&w.w);
            h.key("Escape");
        }
        if h.controls().iter().any(|c| c == "Next") && n % 2 == 0 {
            h.click("Next");
        } else {
            h.key("Enter");
        }
        n += 1;
    }
    h.click("Go on");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn when_due_items_allow_it_a_set_mixes_characters_tones_and_measure_words() {
    // Many more characters than anything else, and they have waited longer.
    let mut h = Host::new();
    let words: Vec<String> = h.env().words.iter().take(30).map(|w| w.w.clone()).collect();
    for (i, w) in words.iter().enumerate() {
        schedule(&h, w, [Recall::Meaning, Recall::Sound, Recall::Form][i % 3], h.now - 5.0 * DAY);
    }
    for w in ["老師", "學生", "朋友"] {
        schedule(&h, w, Recall::Tone, h.now - 2.0);
    }
    for w in ["書", "桌子", "貓"] {
        schedule(&h, w, Recall::Measure, h.now - 1.0);
    }
    assert!(h.text().contains("36 reviews are due."), "{}", h.text());
    assert!(h.text().contains("This level has 9 of them: 3 characters, 3 tones and 3 measure words."), "{}", h.text());
    h.click("Start");
    assert_eq!(h.app().run.ids.len(), 9);
    assert_eq!(kinds(&h.app().run.ids).len(), 3);

    // One word with all three kinds is enough.
    let mut h = Host::with(json!({ "options": { "items": 3 } }));
    for what in [Recall::Measure, Recall::Tone, Recall::Meaning] {
        schedule(&h, "桌子", what, h.now - 1.0);
    }
    h.click("Start");
    assert_eq!(h.app().run.ids, ["桌子|meaning", "桌子|tone", "桌子|measure"], "no question shows the answer of a later one");
}

#[test]
fn only_due_items_are_drawn() {
    let mut h = Host::new();
    let words: Vec<String> = h.env().words.iter().take(60).map(|w| w.w.clone()).collect();
    let mut due = BTreeSet::new();
    for (i, w) in words.iter().enumerate() {
        for what in [Recall::Meaning, Recall::Sound, Recall::Form, Recall::Tone] {
            let late = i % 4 == 0;
            schedule(&h, w, what, if late { h.now - i as f64 } else { h.now + DAY });
            if late {
                due.insert(what.key(w));
            }
        }
    }
    // Level after level, until too little is left.
    let mut seen = BTreeSet::new();
    while h.text_in("count").contains("This level has 9 of them") {
        h.click("Start");
        for k in &h.app().run.ids {
            assert!(due.contains(k), "{k} is not due");
            assert!(seen.insert(k.clone()), "{k} was asked in an earlier level");
        }
        finish(&mut h, |_| false);
        h.click("Go on");
    }
    assert!(seen.len() > 40, "{}", seen.len());
}

#[test]
fn results_go_back_to_the_scheduler() {
    let mut h = Host::new();
    let set = [("書", Recall::Measure), ("老師", Recall::Tone), ("貓", Recall::Meaning), ("水", Recall::Sound), ("狗", Recall::Form)];
    for (w, what) in set {
        schedule(&h, w, what, h.now - 1.0);
    }
    h.click("Start");
    let keys: Vec<String> = h.app().run.ids.clone();
    assert_eq!(keys.len(), 5);
    for (i, k) in keys.iter().enumerate() {
        answer(&mut h, i != 1);
        let c = h.store().reviews()[k];
        assert!(c.due > h.now && c.last == h.now && c.reps == 3, "{k} {c:?}");
        assert_eq!(h.last().detail.as_ref().unwrap()["due"], json!(c.due));
        assert_eq!(c.lapses, u32::from(i == 1), "{k}");
        if i == 1 {
            assert!(c.due < h.now + DAY, "a missed review comes back the same day");
        } else {
            assert!(c.due >= h.now + DAY);
        }
        h.key("Enter");
    }
    h.reload();
    for k in &keys {
        assert!(h.store().reviews()[k].due > h.now);
    }
}

#[test]
fn every_right_answer_takes_one_cell_and_a_missed_question_comes_once_more() {
    let mut h = Host::new();
    h.click("Start");
    assert_eq!(cells_left(&h), 9);
    assert!(h.text().contains("9 of 9 cells left"));
    let first = h.app().run.ids[0].clone();
    answer(&mut h, false);
    assert_eq!(cells_left(&h), 9);
    assert!(h.text().contains("The question comes once more at the end."));
    h.key("Enter");
    answer(&mut h, true);
    assert_eq!(cells_left(&h), 8);
    h.key("Enter");
    while h.app().run.at() < 9 {
        answer(&mut h, true);
        h.key("Enter");
    }
    assert_eq!((h.app().run.id(), cells_left(&h)), (first.as_str(), 1));
    answer(&mut h, true);
    h.key("Enter");
    assert_eq!(h.state(), "done");
    assert!(h.text().contains("Level 1 cleared"), "{}", h.text());
    assert!(h.text().contains("8 of 9"), "{}", h.text());
    let c = h.completes().last().unwrap().clone();
    assert_eq!((&c["cleared"], &c["cellsLeft"], &c["level"], &c["items"]), (&json!(true), &json!(0), &json!(1), &json!(10)));
    h.click("Go on");
    assert!(h.text().contains("Level 2"));
}

#[test]
fn a_question_missed_twice_keeps_its_cell_and_the_level_stays() {
    let mut h = Host::new();
    h.click("Start");
    finish(&mut h, |n| n == 0 || n == 9);
    assert_eq!(h.results().len(), 10);
    assert!(h.text().contains("1 of 9 cells left") && h.text().contains("The level is not cleared yet."), "{}", h.text());
    assert_eq!(h.completes().last().unwrap()["cleared"], json!(false));
    h.click("Go on");
    assert!(h.text().contains("Level 1"));
}

#[test]
fn a_new_learner_gets_a_first_set_that_is_then_scheduled() {
    let mut h = Host::new();
    assert!(h.text().contains("You have no reviews yet."), "{}", h.text());
    assert!(h.text().contains("This first level has 9 easy questions: 3 characters, 3 tones and 3 measure words."), "{}", h.text());
    h.click("Start");
    let keys = h.app().run.ids.clone();
    let words: BTreeSet<&str> = keys.iter().map(|k| Recall::read(k).unwrap().0).collect();
    assert_eq!(words.len(), 9, "nine different words");
    assert!(words.iter().all(|w| h.env().word(w).unwrap().level == 1));
    finish(&mut h, |_| false);
    assert_eq!(h.store().reviews().keys().cloned().collect::<BTreeSet<_>>(), keys.into_iter().collect());
    h.click("Go on");
    h.days_later(20.0);
    assert!(h.text().contains("9 reviews are due."), "{}", h.text());
}

#[test]
fn when_nothing_is_due_it_says_so_and_offers_what_was_practised_longest_ago() {
    let mut h = Host::new();
    let words: Vec<String> = h.env().words.iter().take(20).map(|w| w.w.clone()).collect();
    for (i, w) in words.iter().enumerate() {
        schedule(&h, w, Recall::Meaning, h.now + (3.0 + i as f64) * DAY);
    }
    assert!(h.text().contains("Nothing is due now. The next review is due in 3 days."), "{}", h.text());
    assert!(h.text().contains("This level has 9 questions that you practised longest ago."), "{}", h.text());
    h.click("Start");
    let asked: BTreeSet<String> = h.app().run.ids.iter().cloned().collect();
    assert_eq!(asked, words[..9].iter().map(|w| Recall::Meaning.key(w)).collect());
}

#[test]
fn when_little_is_due_the_learner_can_still_ask_for_only_that() {
    let mut h = Host::new();
    schedule(&h, "書", Recall::Measure, h.now - 1.0);
    schedule(&h, "老師", Recall::Tone, h.now - 1.0);
    schedule(&h, "貓", Recall::Meaning, h.now + 2.0 * DAY);
    assert!(h.text().contains("Only 2 reviews are due."), "{}", h.text());
    assert!(h.text().contains("2 due, 1 you practised longest ago and 6 new and easy."), "{}", h.text());
    h.click("Ask only the 2 due");
    let asked: BTreeSet<&str> = h.app().run.ids.iter().map(String::as_str).collect();
    assert_eq!(asked, BTreeSet::from(["書|measure", "老師|tone"]));
    finish(&mut h, |_| false);
    assert!(h.text().contains("Level 1 cleared"));
}

#[test]
fn due_reviews_of_other_kinds_are_named_and_not_asked() {
    let mut h = Host::new();
    schedule(&h, "水", Recall::Write, h.now - 1.0);
    assert!(h.text().contains("1 due review of other kinds, such as handwriting"), "{}", h.text());
    h.click("Start");
    assert!(!h.app().run.ids.contains(&"水|write".to_string()));
}

/// Every review that can exist for the words of the list has one right answer and three
/// wrong ones, and the question does not show the answer.
#[test]
fn every_word_gives_a_fair_question_of_every_kind() {
    let h = Host::new();
    let (env, store) = (h.env(), h.store());
    let pack: ClassifierPack = env.pack("classifiers").unwrap();
    let mut rng = Rng::new(7);
    let mut ids: Vec<String> = env.words.iter().map(|w| w.w.clone()).collect();
    ids.extend(pack.nouns.iter().map(|n| n.w.clone()));
    let mut measured = 0;
    for id in ids {
        let w = subject(&env, &store, &id).unwrap_or_else(|| panic!("{id} is not in the dictionary"));
        for what in Recall::ALL.into_iter().filter(|r| can_ask(&pack, &w, *r)) {
            let q = Question::new(&mut rng, &env, &pack, &w, what);
            assert_eq!(q.answers.len(), 4, "{id} {what:?}");
            let shown: BTreeSet<String> = q
                .answers
                .iter()
                .map(|a| match what {
                    Recall::Meaning => a.en.clone(),
                    Recall::Sound | Recall::Tone => a.reading(Ruby::Pinyin),
                    _ => a.w.clone(),
                })
                .collect();
            assert_eq!(shown.len(), 4, "{id} {what:?}: {shown:?}");
            assert!(shown.iter().all(|s| !s.is_empty()), "{id} {what:?}");
            if what == Recall::Tone {
                assert!(q.answers.iter().all(|a| a.syl().len() == w.syl.len()));
                assert_eq!(q.answers[q.right].syl(), w.syl);
            }
            measured += usize::from(what == Recall::Measure);
        }
    }
    assert!(measured >= pack.nouns.len());
}

#[test]
fn no_wrong_measure_word_is_one_that_fits_the_noun() {
    let h = Host::new();
    let env = h.env();
    let pack: ClassifierPack = env.pack("classifiers").unwrap();
    for n in &pack.nouns {
        let w = subject(&env, &h.store(), &n.w).unwrap();
        let wrong: Vec<&str> = wrong_measures(&pack, &w).iter().map(|c| c.w.as_str()).collect();
        assert!(wrong.len() >= 8, "{}: {wrong:?}", n.w);
        for c in n.accept.iter().chain(&w.mw).map(String::as_str).chain(["個", "位", "份"]) {
            assert!(!wrong.contains(&c), "{} {c}", n.w);
        }
    }
    let wrong = |w: &str| wrong_measures(&pack, &subject(&env, &h.store(), w).unwrap()).iter().map(|c| c.w.clone()).collect::<Vec<_>>();
    assert!(!wrong("香蕉").contains(&"把".to_string()), "a bunch of bananas is 把");
    assert!(wrong("書").contains(&"隻".to_string()));
}

#[test]
fn the_spoken_tones_of_a_word_are_not_a_wrong_answer() {
    let h = Host::new();
    let w = h.env().word("老闆").unwrap().clone();
    let all: Vec<Vec<u8>> = other_tones(&w).iter().map(|s| s.iter().map(|x| x.tone).collect()).collect();
    assert_eq!(all.len(), 14, "sixteen pairs of tones without the written and the spoken one");
    assert!(!all.contains(&vec![3, 3]) && !all.contains(&vec![2, 3]));
}

#[test]
fn a_question_does_not_show_its_answer() {
    for (w, what, hidden) in [
        ("老師", Recall::Meaning, "ㄌㄠ"),
        ("老師", Recall::Sound, "Right"),
        ("老師", Recall::Form, "ㄌㄠ"),
        ("老師", Recall::Tone, "Right"),
        ("桌子", Recall::Measure, "for flat things"),
    ] {
        let mut h = Host::with(json!({ "options": { "items": 3 } }));
        schedule(&h, w, what, h.now - 1.0);
        h.click("Ask only the 1 due");
        assert!(!h.text().contains(hidden), "{what:?}: {}", h.text());
        let given = h.text_in("prompt");
        match what {
            Recall::Meaning => assert!(!given.contains("teacher")),
            Recall::Form => assert!(!given.contains("老師") && given.contains("teacher")),
            Recall::Sound | Recall::Tone => assert!(given.contains("teacher") && !given.contains('ㄌ')),
            _ => assert!(!given.contains('張') && given.contains("table")),
        }
        answer(&mut h, true);
        assert!(h.text_in("prompt").contains(w), "{}", h.text());
        h.reload();
        assert_eq!(h.state(), "feedback", "a reload keeps the answer");
        h.key("Enter");
        assert_eq!(h.state(), "done");
    }
}

#[test]
fn any_number_of_cells_covers_the_whole_square() {
    for n in 1..=16 {
        let c = boss::cells(n);
        assert_eq!(c.len(), n);
        let area: f32 = c.iter().map(|[_, _, w, h]| w * h).sum();
        assert!((area - 1.0).abs() < 1e-4, "{n}");
    }
}

#[test]
fn the_boss_is_in_the_dictionary_and_not_in_the_questions() {
    let h = Host::new();
    let env = h.env();
    let all: BTreeSet<String> = (1..=12).map(|l| boss::of_level(&env, l, &[])).collect();
    assert_eq!(all.len(), 12, "each of the first twelve levels has its own");
    let first = boss::of_level(&env, 1, &[]);
    assert_ne!(boss::of_level(&env, 1, &[format!("老{first}")]), first);
}

#[test]
fn own_cards_are_reviewed_under_their_own_key() {
    let mut h = Host::with(json!({ "options": { "items": 3 } }));
    let card = OwnCard {
        id: "card-7".into(),
        kind: "word".into(),
        w: "桌子".into(),
        zy: "ㄓㄨㄛ ˙ㄗ".into(),
        en: "my desk".into(),
        ..OwnCard::default()
    };
    h.store().put_card(card);
    schedule(&h, "card-7", Recall::Meaning, h.now - 1.0);
    h.click("Ask only the 1 due");
    assert!(h.controls().iter().any(|c| c.contains("my desk")), "{:?}", h.controls());
    answer(&mut h, true);
    assert!(h.store().reviews()["card-7|meaning"].due > h.now);
    assert_eq!(h.last().note("word"), Some("桌子"));
}
