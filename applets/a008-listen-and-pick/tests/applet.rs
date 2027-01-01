use a008_listen_and_pick::*;
use ts_kit::host::{TestHost, list_of, recorded, shared_checks_with, unrecorded};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        if n == 1 {
            h.key(" ");
            h.click("Play slowly");
            h.settle(5000.0);
        }
        let a = h.app().item().answer;
        if n % 3 == 2 {
            h.click_id(&format!("opt-{}", (a + 1) % 4));
            h.key("b");
            h.settle(6000.0);
        } else {
            h.key(&(a + 1).to_string());
        }
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks_with::<App>(recorded(24), play);
}

#[test]
fn saved_state_reloads_with_the_same_recorded_list() {
    let config = recorded(24);
    let mut h = Host::with(config.clone());
    play(&mut h);
    h.engine.save();
    let own = h.store().own();
    let file = h.export();
    h.reload();
    h.engine.save();
    assert_eq!(h.store().own(), own);
    let mut other = Host::with(config);
    other.import(&file);
    other.engine.save();
    assert_eq!(other.store().own(), own);
}

#[test]
fn four_options_with_one_right() {
    let mut h = Host::with(recorded(24));
    h.click("Start");
    for _ in 0..h.app().run.ids.len() {
        let i = h.app().item().clone();
        assert_eq!(i.options.len(), 4);
        let word = h.app().run.id().to_string();
        let w = h.env().words.iter().find(|w| w.id == word).cloned().unwrap();
        assert_eq!(i.options.iter().filter(|o| o.w == w.w).count(), 1);
        assert_eq!(i.options[i.answer].w, w.w);
        assert_eq!(h.controls().iter().filter(|c| i.options.iter().any(|o| o.w == **c)).count(), 4);
        h.click_id("opt-0");
        assert_eq!(h.last().correct, Some(i.answer == 0));
        h.key("Enter");
    }
}

#[test]
fn wrong_options_share_the_tone_or_the_initial() {
    let h = Host::with(json!({ "options": { "lesson": 0 } }));
    let env = h.env();
    let mut rng = Rng::new(7);
    let mut full = 0;
    for w in &env.words {
        let close = |o: &Word| o.syl.len() == w.syl.len() && pick::shares_tone_or_initial(&w.syl, &o.syl);
        let wrong = pick::confusable(&mut rng, &env, w, 3);
        assert_eq!(wrong.len(), 3, "{}", w.w);
        assert!(wrong.iter().all(|o| o.syl != w.syl && o.w != w.w));
        let can = env.words.iter().filter(|o| o.syl != w.syl && !pick::same_meaning(&o.en, &w.en) && close(o)).count();
        if can >= 6 {
            full += 1;
            assert!(wrong.iter().all(close), "{}: {:?}", w.w, wrong.iter().map(|o| &o.w).collect::<Vec<_>>());
        }
    }
    assert!(full > 200, "only {full} words were tested");
}

#[test]
fn every_replay_is_counted() {
    let mut h = Host::with(recorded(24));
    h.click("Start");
    assert_eq!(h.state(), "playing");
    h.settle(3000.0);
    assert_eq!(h.state(), "choosing");
    for _ in 0..7 {
        h.click("Play the word");
    }
    h.click("Play slowly");
    assert_eq!(h.played.len(), 9);
    h.click_id("opt-0");
    assert_eq!(h.last().detail.as_ref().unwrap()["replays"], 8);
    h.key("Enter");
    h.click_id("opt-0");
    assert_eq!(h.last().detail.as_ref().unwrap()["replays"], 0, "the count starts again with every word");
}

#[test]
fn a_short_list_still_gives_four_options() {
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "a", "hanzi": "買", "zhuyin": "ㄇㄞˇ", "gloss": "to buy", "audio": [{ "speaker": "x", "url": "x.mp3" }] }
    ]}}));
    h.click("Start");
    assert_eq!(h.app().item().options.len(), 4);
}

#[test]
fn a_note_on_every_word_still_gives_four_options() {
    let mut h = Host::with(list_of(40, |w| w["gloss"] = json!(format!("noun, {}", w["gloss"].as_str().unwrap_or_default()))));
    h.click("Start");
    assert!(h.app().items.iter().all(|i| i.options.len() == 4));
}

#[test]
fn meanings_instead_of_characters() {
    let mut h = Host::with(recorded(24));
    h.click("Meanings");
    h.click("Start");
    let i = h.app().item().clone();
    assert!(h.controls().contains(&i.options[2].en));
    assert!(!h.text().contains(&i.options[2].w));
    h.click_id("opt-2");
    assert!(h.text().contains(&i.options[2].w), "the characters appear with the answer");
}

#[test]
fn a_reload_keeps_the_question() {
    let mut h = Host::with(recorded(24));
    h.click("Start");
    h.click_id("opt-1");
    h.key("Enter");
    let before = h.app().item().clone();
    h.reload();
    assert_eq!(h.app().item(), &before);
    assert_eq!(h.state(), "choosing");
    h.click("Play the word");
    assert_eq!(h.state(), "playing");
}

#[test]
fn without_recordings_it_says_so_and_does_not_start() {
    let mut h = Host::with(unrecorded());
    assert_eq!(h.state(), "idle");
    assert!(h.text().contains("Nothing in this list has a recording yet"));
    assert!(!h.controls().iter().any(|c| c == "Start"), "{:?}", h.controls());
    h.key("Enter");
    assert_eq!(h.state(), "idle");
    assert!(h.played.is_empty());
}

#[test]
fn a_word_that_cannot_be_heard_is_not_asked() {
    let mut h = Host::with(recorded(24));
    h.click("Start");
    let first = h.app().item().clone();
    h.sounds_load(false);
    h.reload();
    h.online(false);
    h.engine.reach.forget();
    assert!(h.text().contains("this recording has not been loaded"), "{}", h.text());
    assert!(!h.controls().iter().any(|c| first.options.iter().any(|o| o.w == *c)), "{:?}", h.controls());
    h.key("Enter");
    assert!(h.results().is_empty(), "nothing was judged");
    assert_eq!(h.app().run.count(Mark::Skip), 1);
    h.online(true);
    h.sounds_load(true);
    assert!(h.controls().iter().any(|c| c == "Play the word"), "the question opens again: {:?}", h.controls());
    h.click("Play the word");
    assert_eq!(h.state(), "playing");
}

#[test]
fn a_round_with_nothing_to_hear_goes_back_to_the_start() {
    let mut h = Host::with(recorded(24));
    h.click("Start");
    h.online(false);
    h.engine.reach.forget();
    for _ in 0..h.app().run.ids.len() {
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
    h.click("Practice again");
    assert_eq!(h.state(), "idle");
    assert!(h.text().contains("There is no connection"), "{}", h.text());
}

#[test]
fn only_words_with_a_recording_are_asked() {
    let mut config = recorded(12);
    for w in config["vocab"]["items"].as_array_mut().unwrap().iter_mut().skip(3) {
        w["audio"] = json!([]);
    }
    let mut h = Host::with(config);
    h.click("Start");
    let env = h.env();
    assert!(h.app().run.ids.len() <= 3);
    for _ in 0..h.app().run.ids.len() {
        let w = env.words.iter().find(|w| w.id == h.app().run.id()).unwrap();
        assert!(!w.audio.is_empty(), "{}", w.w);
        let wrong = (h.app().item().answer + 1) % 4;
        let both = env.word(&h.app().item().options[wrong].w).is_some_and(|w| !w.audio.is_empty());
        h.click_id(&format!("opt-{wrong}"));
        assert_eq!(h.controls().iter().any(|c| c == "Hear both words"), both);
        h.key("Enter");
    }
}

#[test]
fn each_lesson_keeps_its_own_place() {
    let lesson = |n: u8| json!({ "options": { "lesson": n, "stay": true } });
    let answer = |h: &mut Host, questions: usize| {
        for _ in 0..questions {
            h.settle(3000.0);
            h.click_id("opt-0");
            h.key("Enter");
        }
        (h.app().run.ids.clone(), h.app().run.marks.len(), h.app().item().clone())
    };
    let at = |h: &Host| (h.app().run.ids.clone(), h.app().run.marks.len(), h.app().item().clone());
    let kept = |h: &Host| h.store().rounds().iter().map(|r| r["wordsFrom"].as_str().unwrap().to_string()).collect::<Vec<_>>();

    let mut h = Host::with(lesson(5));
    h.click("Start");
    let fifth = answer(&mut h, 2);
    h.open(lesson(6));
    assert_eq!((h.state(), kept(&h)), ("idle", vec!["lesson 5".to_string()]));
    h.click("Start");
    let sixth = answer(&mut h, 3);
    h.open(json!({}));
    assert_eq!((h.state(), kept(&h)), ("idle", vec!["lesson 5".into(), "lesson 6".into()]), "Quick practice has a place of its own");
    h.open(lesson(5));
    assert_eq!((at(&h), kept(&h)), (fifth, vec!["lesson 6".to_string()]));
    assert_eq!(h.saved()["wordsFrom"], "lesson 5");
    h.open(lesson(6));
    assert_eq!((at(&h), kept(&h)), (sixth, vec!["lesson 5".to_string()]));
    while h.state() != "done" {
        answer(&mut h, 1);
    }
    h.open(lesson(5));
    h.open(lesson(6));
    assert_eq!((h.state(), kept(&h)), ("idle", vec!["lesson 5".to_string()]), "a finished round doesn't come back");
}

#[test]
fn a_broken_list_of_rounds_does_no_harm() {
    for broken in [json!(7), json!("x"), json!([1, null, {}]), json!([{ "wordsFrom": "lesson 6", "run": 3 }])] {
        let mut h = Host::with(json!({ "options": { "lesson": 5, "stay": true } }));
        h.store().set_rounds(broken.as_array().map_or(&[][..], |a| a.as_slice()));
        h.open(json!({ "options": { "lesson": 6, "stay": true } }));
        assert_eq!(h.state(), "idle");
        h.click("Start");
    }
}
