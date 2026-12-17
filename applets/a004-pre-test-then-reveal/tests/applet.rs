use a004_pre_test_then_reveal::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn meaning(h: &Host, w: &str) -> String {
    h.env().word(w).unwrap().en.clone()
}

/// Picks a wrong and a right meaning, skips one word, types the rest. The waits leave the
/// browser time to draw the screen that the next step needs, and to begin to speak.
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().items.len() {
        h.settle(3000.0);
        h.wait(900.0);
        let i = h.app().items[n].clone();
        let right = i.options.iter().position(|o| *o == meaning(h, &i.w)).unwrap();
        match n {
            0 => h.key(&(right + 1).to_string()),
            1 => {
                h.key(" ");
                h.wait(1500.0);
                h.click_id(&format!("opt-{}", (right + 1) % 4));
            }
            2 => h.click("Skip this word"),
            3 => {
                h.click("Type a guess");
                h.wait(100.0);
                h.type_into("Your guess in English", "a kind of animal");
                h.wait(100.0);
                h.click("Keep this guess");
            }
            4 => {
                h.type_into("Your guess in English", &meaning(h, &i.w));
                h.wait(100.0);
                h.key("Enter");
            }
            _ => {
                h.click("Pick from four");
                h.wait(100.0);
                h.click_id("opt-2");
            }
        }
    }
    h.wait(300.0);
    h.key("Enter");
    h.key("Enter");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_state_is_reached() {
    let mut h = Host::new();
    assert_eq!(h.state(), "idle");
    play(&mut h);
    let mut seen: Vec<&str> = h.steps.iter().map(|s| s.state).collect();
    seen.dedup();
    assert_eq!(seen, ["guessing", "answers-shown", "done"]);
    assert_eq!(h.completes().len(), 1);
    assert_eq!(h.completes()[0]["items"], 6);
    assert_eq!(h.completes()[0]["skipped"], 1);
}

/// Goes through every word of the list, round after round.
#[test]
fn answers_stay_hidden_until_every_word_has_a_guess_or_a_skip() {
    let mut h = Host::new();
    let mut words = 0;
    h.strict = false;
    while h.app().unmet > 0 {
        h.key("Enter");
        let n = h.app().items.len();
        for k in 0..n {
            assert_eq!(h.state(), "guessing");
            assert!(!h.has_id("open") && !h.has_id("next"), "the answers cannot be opened yet");
            let i = h.app().items[k].clone();
            // The four options look the same, so none is shown as the answer, and the
            // meaning of the word stands nowhere else.
            let en = meaning(&h, &i.w);
            assert_eq!(i.options.iter().filter(|o| **o == en).count(), 1);
            assert_eq!(i.options.len(), 4);
            for o in 0..4 {
                assert_eq!(h.attr(&format!("opt-{o}"), "class").as_deref(), Some("opt"));
            }
            let w = h.env().word(&i.w).unwrap().clone();
            for part in h.app().help(&w) {
                assert!(!pick::same_meaning(&part.en, &en), "the part {} gives {} away", part.part, w.w);
            }
            let mut answer = h.text();
            for o in &i.options {
                answer = answer.replacen(o.as_str(), "", 1);
            }
            assert!(!answer.contains(&en) || h.app().help(&w).iter().any(|p| p.en.contains(&en)), "{}: {answer}", w.w);
            if k % 2 == 0 {
                h.click_id("opt-0");
            } else {
                h.click("Skip this word");
            }
            let said = format!("{}{}", h.text(), h.said()).to_lowercase();
            assert!(!said.contains("right") && !said.contains("wrong"), "{said}");
            assert!(!h.sfx.contains(&Sfx::Right) && !h.sfx.contains(&Sfx::Wrong));
        }
        // All have a guess, and the answers are still covered until the learner opens them.
        assert_eq!(h.state(), "guessing");
        for k in 0..n {
            let i = h.app().items[k].clone();
            let row = h.text_in(&format!("row-{k}"));
            let guess = match &i.guess {
                Some(Guess::Pick(s)) => s.clone(),
                _ => "skipped".into(),
            };
            assert!(row.contains("covered") && row.contains(&guess));
            assert!(guess == meaning(&h, &i.w) || !row.contains(&meaning(&h, &i.w)), "{row}");
        }
        h.key("Enter");
        assert_eq!(h.state(), "answers-shown");
        h.key("Enter");
        assert_eq!(h.state(), "done");
        words += n;
    }
    assert_eq!(words, h.env().words.len(), "every word came up once");
    h.strict = true;
    h.check_screen();
    assert!(h.shows("No new words are left"));
}

#[test]
fn wrong_guesses_are_not_logged_as_errors() {
    let mut h = Host::new();
    h.click("Start");
    for k in 0..6 {
        let i = h.app().items[k].clone();
        let en = meaning(&h, &i.w);
        match k {
            5 => h.click("Skip this word"),
            4 => {
                h.click("Type a guess");
                h.type_into("Your guess in English", "something else");
                h.key("Enter");
            }
            _ => h.click_id(&format!("opt-{}", i.options.iter().position(|o| *o != en).unwrap())),
        }
        assert_eq!(h.results().len(), k + 1, "one result for each word");
        let r = h.last();
        assert_eq!(r.note("word"), Some(i.w.as_str()));
        assert_eq!((r.correct, r.error_type, r.skill()), (None, None, None));
        assert_eq!(r.note("mode"), Some("pretest"));
    }
    h.key("Enter");
    h.key("Enter");
    // What the ladder, the notebook and the choice of words read from the log.
    let log = h.store().log();
    assert_eq!(log.len(), 6);
    assert!(log.iter().all(|r| r.correct.is_none() && r.error_type.is_none()));
    assert!(pick::record(&h.store(), "pre-test-then-reveal").is_empty());
    assert!(h.store().words().is_empty() && h.store().reviews().is_empty());
    let sum = h.completes()[0].as_object().unwrap();
    assert!(!sum.contains_key("misses"));
}

#[test]
fn each_word_shows_the_guess_beside_the_meaning() {
    let mut h = Host::new();
    h.click("Start");
    let mut given = vec![];
    for k in 0..6 {
        let i = h.app().items[k].clone();
        match k {
            0 => {
                let right = i.options.iter().position(|o| *o == meaning(&h, &i.w)).unwrap();
                given.push(i.options[right].clone());
                h.click_id(&format!("opt-{right}"));
            }
            1 => {
                h.click("Type a guess");
                h.type_into("Your guess in English", "  my own idea ");
                h.key("Enter");
                given.push("my own idea".into());
                h.click("Pick from four");
            }
            2 => {
                h.key("s");
                given.push("skipped".into());
            }
            _ => {
                given.push(i.options[k - 2].clone());
                h.click_id(&format!("opt-{}", k - 2));
            }
        }
    }
    h.click("Open the answers");
    for (k, g) in given.iter().enumerate() {
        let w = h.app().items[k].w.clone();
        let row = h.text_in(&format!("row-{k}"));
        let at = |s: &str| row.rfind(s).unwrap_or_else(|| panic!("{s:?} is not in {row:?}"));
        assert!(row.contains(&w));
        assert!(at("Your guess") < at(g) && at("Meaning") < at(&meaning(&h, &w)));
        assert!(!row.contains("covered"));
        assert_eq!(row.contains("right"), *g == meaning(&h, &w), "{row}");
    }
}

#[test]
fn only_words_the_learner_has_not_met() {
    let mut h = Host::new();
    let words: Vec<String> = h.env().words.iter().map(|w| w.w.clone()).collect();
    h.other_result("listen-and-pick", Scored::new("x").right(true).word(&words[0]));
    h.other_result("write-from-memory", Scored::new("x").right(true).word("字").with("in", words[1].as_str()));
    h.store().set_word(&words[2], |n| n.status = Some(Status::Learning));
    h.store().set_word(&words[3], |n| n.keyword = Some("only a note".into()));
    let env = h.env();
    let left: Vec<&str> = unmet(&env, &h.store()).iter().map(|w| w.w.as_str()).collect();
    for w in &words[..3] {
        assert!(!left.contains(&w.as_str()), "{w}");
    }
    assert!(left.contains(&words[3].as_str()));
    h.click("Start");
    assert!(h.app().items.iter().all(|i| left.contains(&i.w.as_str())));
}

/// Every word with a meaning part in the pack shows it, unless the part is the answer.
#[test]
fn the_meaning_part_is_shown_as_a_help() {
    let h = Host::new();
    let env = h.env();
    let with: Vec<&str> = env.words.iter().filter(|w| !h.app().help(w).is_empty()).map(|w| w.w.as_str()).collect();
    assert!(with.len() > 100, "{}", with.len());
    assert!(with.contains(&"洗") && with.contains(&"貓"));
    assert!(!with.contains(&"狗"), "the part means dog, which is the answer");
    let vocab = json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "a", "hanzi": "洗", "zhuyin": "ㄒㄧˇ", "gloss": "to wash" }
    ]}});
    let mut h = Host::with(vocab);
    h.click("Start");
    assert!(h.shows("The part 氵 in 洗 means: water"), "{}", h.text());
    h.click_id("opt-1");
    h.key("Enter");
    h.key("Enter");
    assert!(h.shows("You met 1 new word"));
}

#[test]
fn a_reload_keeps_the_guesses_and_the_typed_text() {
    let mut h = Host::new();
    h.click("Start");
    h.click_id("opt-1");
    h.click("Type a guess");
    h.type_into("Your guess in English", "half a gue");
    let before = h.app().items.clone();
    h.reload();
    assert_eq!(h.app().items, before);
    assert_eq!(h.state(), "guessing");
    h.click("Keep this guess");
    assert_eq!(h.app().items[1].guess, Some(Guess::Type("half a gue".into())));
}
