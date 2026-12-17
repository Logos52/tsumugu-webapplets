use a025_speed_round::question::{Item, Kind, ask, kinds};
use a025_speed_round::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn begin(h: &mut Host) {
    h.click("Start");
    h.wait(COUNTDOWN_MS + 50.0);
    assert_eq!(h.state(), "running");
}
/// Answers the question on the screen. The next one comes by itself.
fn answer(h: &mut Host, right: bool) {
    let a = h.app().item.answer;
    h.key(&(if right { a } else { (a + 1) % 4 } + 1).to_string());
}

/// One question about every five seconds, as a careful learner would answer.
fn play(h: &mut Host) {
    h.click("Off: tones too");
    h.click("On: no tone questions");
    begin(h);
    let rights = [true, true, false, true, true, true, false, true, true, true];
    for (n, right) in rights.into_iter().enumerate() {
        if n % 2 == 0 {
            answer(h, right);
        } else {
            let a = h.app().item.answer;
            h.click_id(&format!("opt-{}", if right { a } else { (a + 2) % 4 }));
        }
        h.wait(5_000.0);
    }
    answer(h, true);
    h.wait(10_000.0);
    assert_eq!(h.state(), "time-up");
    h.key("Enter");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
    let mut h = Host::new();
    play(&mut h);
    assert_eq!((h.state(), h.completes().len()), ("results", 1));
}

/// A faster round with tone questions, for a picture of them.
#[test]
fn play_with_tones() {
    let mut h = Host::new();
    h.click("Off: tones too");
    begin(&mut h);
    let mut tones = 0;
    while tones < 3 {
        tones += usize::from(h.app().item.kind == Kind::Tone);
        answer(&mut h, tones % 2 == 0);
        h.wait(4_000.0);
    }
    h.keep("play-tones");
}

#[test]
fn the_round_ends_at_sixty_seconds() {
    // Without an answer, with many answers, and while the result of an answer is shown.
    for every in [f64::MAX, 400.0, 1_900.0] {
        let mut h = Host::new();
        h.click("Start");
        let start = h.now + COUNTDOWN_MS;
        h.wait(COUNTDOWN_MS - 20.0);
        assert_eq!(h.state(), "countdown");
        h.wait(40.0);
        assert_eq!(h.state(), "running");
        let mut next = h.now;
        while h.state() == "running" {
            assert!(h.now < start + ROUND_MS + 500.0, "still running");
            if h.now >= next && h.app().item.chosen.is_none() {
                answer(&mut h, true);
                next = h.now + every;
            }
            h.wait(10.0);
        }
        let took = h.now - start;
        assert!((ROUND_MS - 20.0..=ROUND_MS + 40.0).contains(&took), "the round took {took} ms");
        assert_eq!((h.state(), h.completes().len()), ("time-up", 1));
        assert_eq!(h.completes()[0]["durationMs"], 60_000.0);
    }
}

#[test]
fn an_answer_after_the_end_does_not_count() {
    let mut h = Host::new();
    begin(&mut h);
    answer(&mut h, true);
    h.wait(1_000.0);
    // The page was hidden: no frame was drawn for a minute, then the learner presses.
    h.now += ROUND_MS;
    h.msg(Msg::Pick(0));
    assert_eq!((h.state(), h.results().len()), ("time-up", 1));
}

#[test]
fn the_score_is_accuracy_times_items_answered() {
    for share in [0, 1, 2, 3, 4] {
        let mut h = Host::new();
        begin(&mut h);
        let mut n = 0;
        while h.state() == "running" {
            if h.app().item.chosen.is_none() {
                answer(&mut h, n % 4 < share);
                n += 1;
                // The numbers on the screen agree after every answer.
                let right = h.results().iter().filter(|r| r.correct == Some(true)).count();
                let accuracy = right as f64 / n as f64;
                let score = accuracy * n as f64;
                assert_eq!(h.text_in("score"), format!("{score:.0}"));
                assert_eq!(h.text_in("accuracy"), format!("{:.0} %", accuracy * 100.0));
                assert_eq!(h.text_in("answered"), n.to_string());
            }
            h.wait(250.0);
        }
        assert!(n >= 20, "{n} answers");
        let c = h.completes()[0].clone();
        let (score, accuracy, answered) = (c["score"].as_f64().unwrap(), c["accuracy"].as_f64().unwrap(), c["answered"].as_f64().unwrap());
        assert_eq!(answered as usize, h.results().len());
        assert!((score - accuracy * answered).abs() < 1e-9, "{c}");
        h.key("Enter");
        assert!(h.text().contains(&format!("Score {score}")), "{}", h.text());
    }
}

#[test]
fn tone_questions_are_left_out_on_the_early_level() {
    assert!(Host::new().app().early, "it is on by default");
    assert!(!kinds(true).contains(&Kind::Tone));
    // Every word of the list, many times.
    let h = Host::new();
    let env = h.env();
    let mut rng = Rng::new(5);
    let mut with_tones = 0;
    for w in &env.words {
        for _ in 0..8 {
            let i = ask(&mut rng, &env, w, true);
            assert_ne!(i.kind, Kind::Tone, "{}", w.w);
            four(&i, w);
            let i = ask(&mut rng, &env, w, false);
            with_tones += usize::from(i.kind == Kind::Tone);
            four(&i, w);
        }
    }
    assert!(with_tones > env.words.len(), "they do come when it is off");
    // And in a whole round on the screen.
    for early in [true, false] {
        let mut h = Host::new();
        h.click(if early { "On: no tone questions" } else { "Off: tones too" });
        begin(&mut h);
        let mut tones = 0;
        while h.state() == "running" {
            if h.app().item.chosen.is_none() {
                tones += usize::from(h.shows("Which tone"));
                answer(&mut h, true);
            }
            h.wait(200.0);
        }
        assert_eq!(tones == 0, early, "{tones} tone questions");
        assert_eq!(h.results().iter().filter(|r| r.skill() == Some(Skill::Tone)).count(), tones);
    }
}

/// Four different options, and only one is right.
fn four(i: &Item, w: &Word) {
    assert_eq!(i.options.len(), 4, "{}", w.w);
    let face = |k: usize| match i.kind {
        Kind::Characters => i.options[k].w.clone(),
        Kind::Meaning => i.options[k].en.clone(),
        Kind::Tone => i.options[k].zy.clone(),
    };
    assert_eq!((0..4).map(face).collect::<BTreeSet<_>>().len(), 4, "{}", w.w);
    assert_eq!((&i.options[i.answer].w, &i.options[i.answer].zy), (&w.w, &w.zy));
    if i.kind == Kind::Tone {
        for o in &i.options {
            let s = parse_zhuyin(&o.zy).unwrap();
            assert!(s.iter().zip(&w.syl).all(|(a, b)| a.base == b.base), "only tones differ: {}", o.zy);
        }
    }
}

#[test]
fn a_wrong_answer_lowers_the_accuracy_and_comes_back() {
    let mut h = Host::new();
    begin(&mut h);
    answer(&mut h, true);
    assert_eq!((h.text_in("score").as_str(), h.text_in("accuracy").as_str()), ("1", "100 %"));
    h.wait(400.0);
    let missed = h.app().run.id().to_string();
    answer(&mut h, false);
    assert_eq!((h.text_in("score").as_str(), h.text_in("accuracy").as_str()), ("1", "50 %"));
    assert!(h.text().contains(&h.app().item.word().unwrap().en), "the right answer is shown");
    assert!(h.said().contains(&format!("Option {} was right", h.app().item.answer + 1)));
    h.wait(1_600.0);
    for _ in 0..4 {
        assert_ne!(h.app().run.id(), missed);
        answer(&mut h, true);
        h.wait(400.0);
    }
    assert_eq!(h.app().run.id(), missed);
}

#[test]
fn an_interrupted_round_goes_on_after_a_reload() {
    let mut h = Host::new();
    begin(&mut h);
    answer(&mut h, true);
    h.wait(20_000.0);
    let item = h.app().item.clone();
    h.reload();
    assert_eq!(h.state(), "idle");
    assert!(h.text().contains("40 seconds left and a score of 1"), "{}", h.text());
    h.click("Go on");
    assert_eq!(h.state(), "countdown");
    let start = h.now + COUNTDOWN_MS;
    h.wait(COUNTDOWN_MS + 50.0);
    assert_eq!((h.state(), &h.app().item), ("running", &item));
    while h.state() == "running" {
        h.wait(10.0);
    }
    assert!((39_800.0..40_200.0).contains(&(h.now - start)), "{}", h.now - start);
    assert_eq!(h.results().len(), 1);
}

#[test]
fn a_short_list_is_enough() {
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "a", "hanzi": "買", "zhuyin": "ㄇㄞˇ", "gloss": "to buy" }
    ]}}));
    begin(&mut h);
    for _ in 0..10 {
        assert_eq!(h.app().item.options.len(), 4);
        answer(&mut h, true);
        h.wait(400.0);
    }
    assert_eq!(h.text_in("score"), "10");
}
