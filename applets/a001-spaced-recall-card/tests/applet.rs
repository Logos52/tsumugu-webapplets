use a001_spaced_recall_card::deck::{DIRS, Fact, plan};
use a001_spaced_recall_card::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;
const DAY: f64 = 86_400_000.0;

/// Turns the card and rates it. The card then leaves by itself.
fn rate(h: &mut Host, r: &str) {
    h.key(" ");
    h.click(r);
    h.wait(700.0);
}
fn key(h: &Host) -> String {
    h.app().run.id().to_string()
}
fn date(h: &Host, key: &str) -> f64 {
    h.store().reviews()[key].due
}
/// Puts a date into the schedule, as another applet would.
fn schedule(h: &Host, w: &str, what: Recall, due: f64) {
    let s = ts_kit::sched::fsrs::State::Review;
    h.store().set_review(
        &what.key(w),
        review::Card { state: s, due, last: due - 3.0 * DAY, stability: 3.0, difficulty: 5.0, reps: 2, ..Default::default() },
    );
}
/// Only cards that are due, none that is new.
fn no_new() -> Value {
    json!({ "options": { "new": 0 } })
}

fn play(h: &mut Host) {
    // Other choices of cards, and a session that is stopped.
    h.click_id("dir-form");
    h.click_id("dir-form");
    h.click("Start");
    h.key(" ");
    h.wait(900.0);
    h.click("Good");
    h.wait(700.0);
    h.click("Stop here");
    h.click("Change the cards");
    h.click("Start");
    let mut n = 0;
    while h.state() != "done" {
        h.click("Turn the card");
        h.wait(900.0);
        if n == 0 {
            h.click("Play the word");
            h.wait(900.0);
            h.key("p");
            h.wait(900.0);
            let w = h.app().card().unwrap().0.to_string();
            h.tap_word(&w);
            h.key("Escape");
        }
        h.key(if n == 2 { "1" } else { ["3", "4", "2"][n % 3] });
        h.wait(700.0);
        n += 1;
    }
}

/// The two directions that a first session with all three does not reach.
#[test]
fn a_session_of_meaning_to_characters_and_one_of_characters_to_sound() {
    let mut h = Host::new();
    for (off, on) in [("dir-meaning", "dir-sound"), ("dir-sound", "dir-form")] {
        h.click_id(off);
        h.click_id(on);
        h.click("Start");
        for r in ["1", "3"] {
            h.key(" ");
            h.wait(900.0);
            h.key(r);
            h.wait(700.0);
        }
        h.click("Stop here");
        h.click("Change the cards");
    }
    h.keep("play-directions");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn good_on_a_new_card_stores_a_later_date_and_a_reload_keeps_it() {
    let mut h = Host::new();
    h.click("Start");
    let k = key(&h);
    assert!(h.store().reviews().is_empty());
    h.key(" ");
    h.key("3");
    assert_eq!(h.state(), "rated");
    let due = date(&h, &k);
    assert!(due > h.now);
    assert_eq!(h.last().detail.as_ref().unwrap()["due"], json!(due), "the log has the date");
    h.reload();
    assert_eq!(date(&h, &k), due);
    assert_eq!(h.state(), "prompt", "the next card, because the rated one had already been answered");
    assert_ne!(key(&h), k);
}

#[test]
fn the_three_directions_are_separate_cards_with_separate_dates() {
    let mut h = Host::with(no_new());
    for d in DIRS {
        schedule(&h, "桌子", d, h.now - 1.0);
    }
    h.click("Start");
    assert_eq!(h.app().run.ids, ["桌子|meaning", "桌子|sound", "桌子|form"]);
    for (front, hidden, r) in [("桌子", "table", "Easy"), ("桌子", "ㄓㄨㄛ", "Good"), ("table", "桌子", "Hard")] {
        assert!(h.text().contains(front), "{}", h.text());
        assert!(!h.text().contains(hidden), "{hidden} is the answer: {}", h.text());
        rate(&mut h, r);
    }
    let dates: BTreeSet<u64> = DIRS.iter().map(|d| date(&h, &d.key("桌子")) as u64).collect();
    assert_eq!(dates.len(), 3, "each card has its own date");
}

/// Every word of the list gives three cards, and no card shows its answer before it is turned.
#[test]
fn no_card_of_any_word_shows_its_answer_before_it_is_turned() {
    let h = Host::new();
    let words: Vec<(String, String)> = h.env().words.iter().map(|w| (w.w.clone(), w.en.clone())).collect();
    for part in words.chunks(40) {
        let mut h = Host::with(no_new());
        h.strict = false;
        for (w, _) in part {
            for d in DIRS {
                schedule(&h, w, d, h.now - 1.0);
            }
        }
        h.click("Start");
        assert_eq!(h.app().run.ids.len(), part.len() * 3);
        while h.state() == "prompt" {
            let (w, d) = h.app().card().map(|(w, d)| (w.to_string(), d)).unwrap();
            let en = &part.iter().find(|x| x.0 == w).unwrap().1;
            let hidden = if d == Recall::Form { &w } else { en };
            if d != Recall::Sound {
                assert!(!h.text_in("card").contains(hidden.as_str()), "{w} {d:?}");
            }
            h.key(" ");
            assert!(h.text_in("card").contains(hidden.as_str()), "{w} {d:?}");
            h.key("4");
            h.wait(700.0);
        }
        assert_eq!(h.state(), "done");
    }
}

#[test]
fn with_no_cards_due_it_shows_done_and_sends_the_counts() {
    let mut h = Host::with(no_new());
    h.click("Start");
    assert_eq!(h.state(), "done");
    assert_eq!((&h.completes()[0]["reviewed"], &h.completes()[0]["lapsed"]), (&json!(0), &json!(0)));
    h.click("Back to the start");
    assert_eq!(h.state(), "idle");

    schedule(&h, "桌子", Recall::Meaning, h.now - 1.0);
    schedule(&h, "書", Recall::Meaning, h.now - 2.0);
    h.click("Start");
    rate(&mut h, "Again");
    rate(&mut h, "Good");
    assert_eq!(key(&h), "書|meaning", "the forgotten card comes back");
    rate(&mut h, "Again");
    rate(&mut h, "Good");
    assert_eq!(h.state(), "done");
    let c = h.completes().last().unwrap();
    assert_eq!((&c["reviewed"], &c["lapsed"]), (&json!(2), &json!(1)));
    assert!(h.text().contains("The next card is due in 1 day"), "{}", h.text());
    assert_eq!(h.results().len(), 4, "one result for each rating");
}

#[test]
fn every_rating_button_shows_its_next_date() {
    let mut h = Host::new();
    h.click("Start");
    h.key(" ");
    assert_eq!(
        h.controls().iter().filter(|c| ["Again 1 min", "Hard 6 min", "Good 10 min", "Easy 8 days"].contains(&c.as_str())).count(),
        4
    );
}

#[test]
fn the_filter_chooses_the_directions() {
    let mut h = Host::with(no_new());
    for d in DIRS {
        schedule(&h, "桌子", d, h.now - 1.0);
    }
    h.click_id("dir-meaning");
    h.click_id("dir-form");
    h.click("Start");
    assert_eq!(h.app().run.ids, ["桌子|sound"]);
    h.key(" ");
    h.key("3");
    h.wait(700.0);
    h.click("Back to the start");
    h.click_id("dir-sound");
    h.click("Start");
    assert_eq!(h.state(), "idle", "with no direction there is nothing to start");
    assert!(h.text().contains("Choose at least one"));
}

#[test]
fn new_words_come_from_easy_to_hard_and_at_most_ten() {
    let h = Host::new();
    let (env, store) = (h.env(), h.store());
    let mut seen: Vec<u8> = Vec::new();
    for round in 0..200 {
        let now = h.now + f64::from(round) * DAY;
        let new = plan(&env, &store, now, &DIRS, 10).new;
        if new.is_empty() {
            break;
        }
        assert!(new.len() <= 10);
        let words: BTreeSet<&str> = new.iter().map(|k| Recall::read(k).unwrap().0).collect();
        assert_eq!(words.len(), new.len(), "one new card for each word");
        for k in &new {
            let (w, d) = Recall::read(k).unwrap();
            if d == Recall::Meaning {
                seen.push(env.word(w).unwrap().level);
            }
            // Far away, so that only new cards matter here.
            schedule(&h, w, d, now + 900.0 * DAY);
        }
    }
    assert_eq!(seen.len(), env.words.len(), "every word came up");
    assert!(seen.is_sorted(), "{seen:?}");
    assert_eq!(store.reviews().len(), env.words.len() * 3);
    let few = Host::with(json!({ "options": { "new": 3 } }));
    assert!(few.text().contains("3 new cards"), "{}", few.text());
}

#[test]
fn own_cards_show_their_sentence_and_have_their_own_date() {
    let mut h = Host::with(json!({ "options": { "new": 1, "directions": ["meaning"] } }));
    h.store().put_card(OwnCard {
        id: "card-7".into(),
        kind: "sentence".into(),
        w: "桌子".into(),
        zy: "ㄓㄨㄛ ˙ㄗ".into(),
        en: "my desk".into(),
        sentence: Some("桌子".into()),
        sentence_en: Some("The translation".into()),
        ..OwnCard::default()
    });
    h.click("Start");
    assert_eq!(key(&h), "card-7|meaning");
    assert!(!h.text().contains("The translation"));
    h.key(" ");
    assert!(h.text().contains("my desk") && h.text().contains("The translation"), "{}", h.text());
    h.key("3");
    h.wait(700.0);
    assert!(h.store().reviews().contains_key("card-7|meaning"));
    assert!(!h.store().reviews().contains_key("桌子|meaning"));
    assert_eq!(h.last().note("word"), Some("桌子"));
    // The card is thrown away while its date stays behind.
    h.store().remove_card("card-7");
    h.days_later(2.0);
    assert!(Fact::find(&h.env(), &h.store(), "card-7").is_none());
    assert!(plan(&h.env(), &h.store(), h.now, &DIRS, 10).due.is_empty());
}

#[test]
fn the_back_shows_the_learners_keyword_and_story() {
    let mut h = Host::with(no_new());
    schedule(&h, "桌子", Recall::Meaning, h.now - 1.0);
    h.store().set_word("桌子", |n| (n.keyword, n.mnemonic) = (Some("jaw".into()), Some("a jaw on a desk".into())));
    h.click("Start");
    assert!(!h.text().contains("jaw"));
    h.key(" ");
    assert!(h.text().contains("Your keyword: jaw") && h.text().contains("Your story: a jaw on a desk"));
}

#[test]
fn a_card_reviewed_in_another_applet_is_not_asked_again() {
    let mut h = Host::with(no_new());
    schedule(&h, "桌子", Recall::Meaning, h.now - 2.0);
    schedule(&h, "書", Recall::Meaning, h.now - 1.0);
    h.click("Start");
    schedule(&h, "書", Recall::Meaning, h.now + DAY);
    rate(&mut h, "Good");
    assert_eq!(h.state(), "done");
}

#[test]
fn a_reload_keeps_the_card_and_its_side() {
    let mut h = Host::new();
    h.click("Start");
    rate(&mut h, "Good");
    h.key(" ");
    let k = key(&h);
    h.reload();
    assert_eq!((key(&h), h.state()), (k, "revealed"));
    h.key("3");
    h.wait(700.0);
    assert_eq!(h.state(), "prompt");
}
