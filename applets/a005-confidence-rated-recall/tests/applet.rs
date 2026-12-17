use a005_confidence_rated_recall::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn wrong_one(h: &Host, error: Option<ErrorType>) -> usize {
    let i = &h.app().item;
    let bases = |o: &str| syl(o).into_iter().map(|s| s.base).collect::<Vec<_>>();
    let fits = |k: usize| match error {
        Some(ErrorType::Tone) => bases(&i.options[k]) == bases(&i.options[i.answer]),
        Some(_) => bases(&i.options[k]) != bases(&i.options[i.answer]),
        None => true,
    };
    (0..4).find(|k| *k != i.answer && fits(*k)).unwrap_or((i.answer + 1) % 4)
}

/// Picks, says how sure, checks: with keys and with the mouse, and every third one wrong.
fn round(h: &mut Host) {
    for n in 0..h.app().run.ids.len() {
        let a = h.app().item.answer;
        match n % 3 {
            0 => {
                h.key(&(a + 1).to_string());
                h.key("s");
                h.key("Enter");
            }
            1 => {
                let w = wrong_one(h, Some(ErrorType::Tone));
                h.click("Unsure");
                h.click("Sure");
                h.click_id(&format!("opt-{a}"));
                h.click_id(&format!("opt-{w}"));
                h.click("Check");
                h.wait(1500.0);
            }
            _ => {
                let pick = if n == 5 { wrong_one(h, None) } else { a };
                h.click_id(&format!("opt-{pick}"));
                h.key("u");
                h.key("Enter");
            }
        }
        if n == 2 {
            h.wait(1500.0);
            h.click("Play the word");
            h.wait(1500.0);
            h.click("Next");
        } else {
            h.wait(1500.0);
            h.key("Enter");
        }
    }
}

fn play(h: &mut Host) {
    h.click("See your sure and unsure answers");
    h.click("Back");
    h.click("Start");
    round(h);
    h.click("See your sure and unsure answers");
    h.wait(100.0);
    h.key("Enter");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn check_stays_disabled_until_both_are_set() {
    let on = |h: &Host| h.controls().iter().any(|c| c == "Check");
    for first_the_answer in [true, false] {
        let mut h = Host::new();
        h.click("Start");
        assert_eq!((on(&h), h.state()), (false, "answering"));
        h.key("Enter");
        if first_the_answer {
            h.click_id("opt-2");
            assert_eq!((on(&h), h.state()), (false, "answering"));
        } else {
            h.click("Sure");
            assert_eq!((on(&h), h.state()), (false, "confidence-set"));
        }
        h.msg(Msg::Check);
        assert!(h.results().is_empty(), "nothing is checked yet");
        if first_the_answer {
            h.click("Unsure")
        } else {
            h.click_id("opt-0")
        }
        assert_eq!((on(&h), h.state()), (true, "confidence-set"));
        h.click("Check");
        assert_eq!((h.state(), h.results().len()), ("checked", 1));
        let sure = if first_the_answer { Confidence::Unsure } else { Confidence::Sure };
        assert_eq!(h.last().confidence, Some(sure));
    }
}

#[test]
fn the_four_counts_equal_the_logged_items() {
    let mut h = Host::new();
    // An answer in another applet is not counted.
    h.other_result("listen-and-pick", Scored::new("x").right(true).confidence(Confidence::Sure));
    for rounds in 1..=3 {
        h.click(if rounds == 1 { "Start" } else { "Practise again" });
        round(&mut h);
        h.click("See your sure and unsure answers");
        assert_eq!(h.state(), "calibration-view");
        let n = |id: &str| h.text_in(id).trim().parse::<usize>().unwrap();
        let of = |c: Confidence, right: bool| h.results().iter().filter(|r| (r.confidence, r.correct) == (Some(c), Some(right))).count();
        for (id, c, right) in [
            ("sure-right", Confidence::Sure, true),
            ("sure-wrong", Confidence::Sure, false),
            ("unsure-right", Confidence::Unsure, true),
            ("unsure-wrong", Confidence::Unsure, false),
        ] {
            assert_eq!(n(id), of(c, right), "{id}");
            assert!(n(id) > 0, "{id} was not tested");
        }
        let all = n("sure-right") + n("sure-wrong") + n("unsure-right") + n("unsure-wrong");
        assert_eq!(all, h.results().len());
        assert_eq!(all, 10 * rounds);
        assert_eq!(all, counts(&h.env(), &h.store()).all());
        h.click("Back");
        assert_eq!(h.state(), "done");
    }
}

#[test]
fn wrong_tones_with_sure_are_listed_by_word() {
    let mut h = Host::new();
    h.click("Start");
    let (mut want, mut not) = (vec![], vec![]);
    for n in 0..10 {
        let word = h.app().word(&h.env()).unwrap().w.clone();
        let kind = if n % 2 == 0 { ErrorType::Tone } else { ErrorType::Syllable };
        let i = wrong_one(&h, Some(kind));
        let sure = n % 4 < 2;
        h.click_id(&format!("opt-{i}"));
        h.click(if sure { "Sure" } else { "Unsure" });
        h.click("Check");
        let hit = sure && h.last().error_type == Some(ErrorType::Tone);
        if hit {
            want.push((word, h.last().note("chosen").unwrap().to_string()))
        } else {
            not.push(word)
        }
        h.key("Enter");
    }
    assert!(want.len() >= 3 && not.len() >= 3);
    h.click("See your sure and unsure answers");
    let list = h.text_in("sure-tones");
    for (w, chosen) in &want {
        assert!(list.contains(w.as_str()), "{w} in {list}");
        assert!(list.split_whitespace().collect::<String>().contains(&chosen.replace(' ', "")), "{chosen} in {list}");
    }
    let listed = sure_tones(&h.env(), &h.store());
    assert_eq!(listed.len(), want.len());
    assert!(listed.iter().all(|t| !not.contains(&t.w)));
    // The list and the view are still there after a reload.
    h.reload();
    assert_eq!((h.state(), h.text_in("sure-tones")), ("calibration-view", list));
}

/// For every word of the list: four different readings, one of them right, and the others
/// differ in a tone or in a syllable that sounds alike.
#[test]
fn four_readings_that_are_close() {
    let h = Host::new();
    let mut rng = Rng::new(3);
    for w in &h.env().words {
        for _ in 0..12 {
            let wrong = readings::wrong(&mut rng, w);
            assert_eq!(wrong.len(), 3, "{}", w.w);
            let all: BTreeSet<String> = wrong.iter().chain([&w.syl]).map(|r| zy(r)).collect();
            assert_eq!(all.len(), 4, "{}: {all:?}", w.w);
            for r in &wrong {
                assert_eq!(syl(&zy(r)), *r, "{}", w.w);
                assert_eq!(r.len(), w.syl.len());
                for (a, b) in r.iter().zip(&w.syl) {
                    assert!(a.base == b.base || readings::alike(&b.base).contains(&a.base), "{}: {}", w.w, zy(r));
                    assert!(b.tone != 5 || a.tone == 5, "a neutral tone is not asked: {}", w.w);
                }
            }
        }
    }
}

#[test]
fn a_reading_as_it_is_spoken_is_not_a_wrong_option() {
    let h = Host::new();
    let w = h.env().word("你好").cloned().unwrap();
    let mut rng = Rng::new(1);
    for _ in 0..200 {
        assert!(readings::wrong(&mut rng, &w).iter().all(|r| zy(r) != "ㄋㄧˊ ㄏㄠˇ"));
    }
}

#[test]
fn a_reload_keeps_the_choices() {
    let mut h = Host::new();
    h.click("Start");
    h.click_id("opt-3");
    h.click("Unsure");
    let before = (h.app().item.clone(), h.text());
    h.reload();
    assert_eq!((h.app().item.clone(), h.text()), before);
    h.click("Check");
    assert_eq!(h.state(), "checked");
}

#[test]
fn the_reading_is_not_marked_before_the_check() {
    let mut h = Host::with(json!({ "ruby": "pinyin" }));
    h.click("Start");
    assert!(!h.controls().iter().any(|c| c == "Play the word"));
    h.click_id("opt-1");
    h.click("Sure");
    assert!(!h.all_text().contains("Right"));
}
