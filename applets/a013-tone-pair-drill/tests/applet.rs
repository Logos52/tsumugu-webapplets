use a013_tone_pair_drill::words::{Pair, ROUND, Trial, is_clear};
use a013_tone_pair_drill::*;
use ts_kit::host::{TestHost, list_of, shared_checks_with, unrecorded, walk};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn seeded(seed: u32) -> Host {
    Host::with(json!({ "seed": seed }))
}

fn press(h: &mut Host, p: Pair) {
    h.click_id(&format!("one-{}", p[0] - 1));
    h.click_id(&format!("two-{}", p[1] - 1));
}

fn wrong(p: Pair) -> Pair {
    [p[0], p[1] % 5 + 1]
}

fn is(h: &Host) -> Pair {
    h.app().trial().pair
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..ROUND {
        h.settle(3000.0);
        let right = is(h);
        match n {
            0 => {
                h.key(" ");
                h.settle(3000.0);
                h.click("Play slowly");
                h.settle(3000.0);
                h.click_id(&format!("one-{}", right[0] % 4));
                press(h, right);
            }
            1 | 4 => {
                press(h, wrong(right));
                h.settle(3000.0);
                if h.has_id("both") {
                    h.click_id("both");
                    h.settle(5000.0);
                }
                h.click("Play the word");
            }
            2 => {
                h.click_id(&format!("two-{}", right[1] - 1));
                h.key(&right[0].to_string());
            }
            _ => {
                h.key(&right[0].to_string());
                h.key(&right[1].to_string());
            }
        }
        h.settle(3000.0);
        if n % 2 == 0 || n == 1 { h.click_id("next") } else { h.key("Enter") }
    }
    let row = h.controls().into_iter().find(|c| c.starts_with("Play ")).unwrap();
    h.click(&row);
    h.settle(3000.0);
    h.click("Practice again");
}

#[test]
fn shared() {
    shared_checks_with::<App>(json!({ "seed": 7 }), play);
}

#[test]
fn the_answer_is_judged_with_the_second_press_in_any_order() {
    let mut h = seeded(3);
    h.click("Start");
    let p = is(&h);
    h.click_id(&format!("two-{}", p[1] - 1));
    assert_eq!((h.state(), h.results().len()), ("playing", 0));
    assert_eq!(h.attr(&format!("two-{}", p[1] - 1), "aria-pressed").as_deref(), Some("true"));
    h.click_id(&format!("one-{}", p[0] % 4));
    assert_eq!((h.state(), h.last().correct), ("feedback", Some(false)));
    h.key("Enter");
    let p = is(&h);
    h.click_id(&format!("one-{}", p[0] % 4));
    h.click_id(&format!("one-{}", p[0] - 1));
    assert_eq!(h.results().len(), 1, "the first tone can be changed");
    h.click_id(&format!("two-{}", p[1] - 1));
    assert_eq!(h.last().correct, Some(true));
    let d = h.last().detail.as_ref().unwrap();
    assert_eq!(d["expected"], json!(p));
}

#[test]
fn number_keys_answer_the_first_syllable_and_then_the_second() {
    let mut h = seeded(4);
    h.click("Start");
    let p = is(&h);
    h.key(&p[0].to_string());
    assert_eq!(h.app().chosen, [Some(p[0]), None]);
    h.key(&p[1].to_string());
    assert_eq!(h.last().correct, Some(true));
}

#[test]
fn a_round_has_ten_pairs_and_never_the_same_voice_twice_in_a_row() {
    for seed in 1..=20 {
        let mut h = seeded(seed);
        h.click("Start");
        let of = h.app().trials.clone();
        assert_eq!(of.len(), ROUND);
        assert_eq!(of.iter().map(|t| t.pair).collect::<BTreeSet<_>>().len(), ROUND, "seed {seed}");
        assert_eq!(of.iter().map(|t| &t.w).collect::<BTreeSet<_>>().len(), ROUND);
        let twice = of.windows(2).filter(|w| w[0].voice == w[1].voice).count();
        assert!(twice <= 1, "seed {seed}: {twice}");
        for t in &of {
            assert!(is_clear(&t.w, &t.voice), "{} by {}", t.w, t.voice);
            assert!(!["阿迪", "金多恩"].contains(&t.voice.as_str()));
        }
    }
}

#[test]
fn most_pairs_of_tones_have_a_word() {
    let h = seeded(1);
    let pairs: BTreeSet<Pair> = h.app().pool.iter().map(|t: &Trial| t.pair).collect();
    assert!(pairs.len() >= 16, "{pairs:?}");
    assert!(!pairs.contains(&[3, 3]), "two third tones are said as 2 and 3");
    let words: BTreeSet<&str> = h.app().pool.iter().map(|t| t.w.as_str()).collect();
    assert!(words.len() > 90 && !words.contains("你好"));
}

#[test]
fn the_word_is_hidden_before_the_answer_and_a_wrong_one_gets_an_example() {
    let mut h = seeded(2);
    h.click("Start");
    let mut examples = 0;
    for _ in 0..ROUND {
        let t = h.app().trial().clone();
        assert!(!h.all_text().contains(&t.w) && !h.text().contains(&t.en));
        press(&mut h, wrong(t.pair));
        let chosen = wrong(t.pair);
        let head = match (chosen[0] == t.pair[0], chosen[1] == t.pair[1]) {
            (true, false) => "The first tone is right",
            (false, true) => "The second tone is right",
            _ => "Not these two",
        };
        assert!(h.text().contains(&t.w) && h.text().contains(head) && h.text().contains("This is "));
        let example = h.app().example(wrong(t.pair)).cloned();
        assert_eq!(h.has_id("both"), example.is_some());
        if let Some(o) = example {
            assert_eq!(o.pair, wrong(t.pair));
            assert!(h.text().contains(&o.w));
            h.click_id("both");
            let said: Vec<&str> = h.played.last().unwrap().clips.iter().map(|c| c.text.as_str()).collect();
            assert_eq!(said, [t.w.as_str(), o.w.as_str()]);
            examples += 1;
        }
        h.click_id("next");
    }
    assert!(examples >= 6 && h.state() == "done");
}

#[test]
fn missed_pairs_come_back_and_leave_room_for_new_ones() {
    let mut h = seeded(5);
    h.click("Start");
    for _ in 0..ROUND {
        let p = is(&h);
        press(&mut h, p);
        h.key("Enter");
    }
    h.click_id("again");
    let missed: BTreeSet<Pair> = h.app().trials.iter().map(|t| t.pair).collect();
    for _ in 0..ROUND {
        let p = is(&h);
        press(&mut h, wrong(p));
        h.click_id("next");
    }
    h.click_id("again");
    let back = h.app().trials.iter().filter(|t| missed.contains(&t.pair)).count();
    assert!((4..ROUND).contains(&back), "{back}");
}

#[test]
fn a_reload_keeps_the_answer() {
    let mut h = seeded(6);
    h.click("Start");
    let p = is(&h);
    press(&mut h, wrong(p));
    h.reload();
    assert_eq!((h.state(), h.app().chosen), ("feedback", wrong(p).map(Some)));
    h.click("Play the word");
    assert!(h.errors().is_empty());
}

#[test]
fn without_clear_recordings_there_is_nothing_to_start() {
    let h = Host::with(unrecorded());
    assert!(!h.has_id("go") && h.state() == "idle");
    let h = Host::with(list_of(usize::MAX, |w| w["audio"].as_array_mut().unwrap().retain(|a| a["speaker"] == "阿迪")));
    assert!(!h.has_id("go") && h.shows("whose tones are clear"));
}

#[test]
fn random_presses_never_break_it() {
    for seed in 1..=3 {
        walk::<App>("the word list", json!({}), seed);
    }
}

#[test]
fn a_tone_that_was_right_is_called_right() {
    let mut h = seeded(3);
    h.click("Start");
    for (at, head) in [(0, "The first tone is right"), (1, "The second tone is right")] {
        let t = h.app().trial().clone();
        let mut chosen = t.pair;
        chosen[1 - at] = if t.pair[1 - at] == 1 { 2 } else { 1 };
        press(&mut h, chosen);
        assert!(h.text().contains(head), "{}", h.text());
        h.click_id("next");
    }
}
