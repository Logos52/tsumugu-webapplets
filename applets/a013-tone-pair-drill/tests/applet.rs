use a013_tone_pair_drill::words::{Entry, Pair, ROUND, label};
use a013_tone_pair_drill::*;
use ts_kit::host::{TestHost, recorded, shared_checks_with};
use ts_kit::lang::sandhi::Rule;
use ts_kit::prelude::*;

type Host = TestHost<App>;

/// The words of the list that fit, each recorded by two people. With `some`, every so many.
fn list(some: usize) -> Value {
    let mut c = recorded(usize::MAX);
    let items = c["vocab"]["items"].as_array_mut().unwrap();
    items.retain(|w| w["hanzi"].as_str().unwrap().chars().count() == 2);
    let mut n = 0;
    items.retain(|w| {
        n += 1;
        n % some == 0 || w["hanzi"] == "水果"
    });
    for w in items {
        let silence = w["audio"][0]["url"].as_str().unwrap().to_string();
        let one = |s| json!({ "speaker": format!("Speaker {s}"), "url": format!("{silence}#{s}-{}", w["hanzi"].as_str().unwrap()) });
        w["audio"] = (1..=2).map(one).collect();
    }
    // The list has no word with 一 or 不, so these come from the dictionary.
    let silence = c["vocab"]["items"][0]["audio"][0]["url"].clone();
    for (w, en) in [("你好", "hello"), ("一樣", "the same"), ("一起", "together"), ("不是", "is not"), ("不用", "need not")] {
        let item = json!({ "id": format!("x-{w}"), "hanzi": w, "gloss": en, "audio": [
            { "speaker": "Speaker 1", "url": silence }, { "speaker": "Speaker 2", "url": silence }] });
        c["vocab"]["items"].as_array_mut().unwrap().push(item);
    }
    c
}

fn pick(h: &mut Host, p: Pair) {
    h.click_id(&format!("pair-{}", label(p)));
}

/// A pair that is not the answer.
fn wrong(e: &Entry) -> Pair {
    [e.spoken[0], e.spoken[1] % 5 + 1]
}

/// Plays rounds until `seen` says it has enough. Every answer is right.
fn rounds(h: &mut Host, most: usize, mut seen: impl FnMut(&Host, &Entry) -> bool) {
    h.click("Start");
    for _ in 0..most {
        for _ in 0..h.app().run.ids.len() {
            let e = h.app().entry().clone();
            pick(h, e.spoken);
            if seen(h, &e) {
                return;
            }
            h.key("Enter");
        }
        h.click("Practise again");
    }
    panic!("not everything came up in {most} rounds");
}

/// Uses the keys, the rows and the cells. Every third answer is wrong, and the first word
/// that changes a tone is answered with its dictionary tones.
fn play(h: &mut Host) {
    h.click("Start");
    let mut fooled = false;
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        let e = h.app().entry().clone();
        if n == 1 {
            h.key(" ");
            h.settle(3000.0);
            h.click("Play slowly");
            h.settle(3000.0);
            h.click("First tone 4");
            h.click("First tone 4");
        }
        if e.rule.is_some() && !fooled {
            fooled = true;
            pick(h, e.citation);
        } else if n % 3 == 2 {
            pick(h, wrong(&e));
            h.settle(3000.0);
            h.click("Play the word");
            h.settle(3000.0);
            h.click_id("next");
            continue;
        } else if n % 2 == 0 {
            h.key(&e.spoken[0].to_string());
            h.key(&e.spoken[1].to_string());
        } else {
            h.click(&format!("First tone {}", e.spoken[0]));
            pick(h, e.spoken);
        }
        h.settle(3000.0);
        h.key("Enter");
    }
    h.settle(3000.0);
    let names: Vec<String> = h.controls().into_iter().filter(|c| c.starts_with("Play ")).collect();
    h.click(&names[0]);
    h.settle(3000.0);
}

#[test]
fn shared() {
    shared_checks_with::<App>(list(5), play);
}

#[test]
fn the_grid_covers_every_tone_pair_with_a_neutral_second_syllable() {
    let mut h = Host::with(list(1));
    h.click("Start");
    let cells: Vec<String> = h.controls().into_iter().filter(|c| c.len() == 3 && c.contains('-')).collect();
    let all: Vec<String> = (1..=4).flat_map(|a| (1..=5).map(move |b| label([a, b]))).collect();
    assert_eq!(cells, all);
    assert!(h.text().contains("5 is the neutral tone"));
    // Every word that can be asked has its answer in the grid, and every pair that is spoken
    // has a word. 3-3 is never spoken: it becomes 2-3.
    let words = &h.app().words.all;
    assert!(words.iter().all(|e| all.contains(&label(e.spoken))));
    for p in &all {
        assert_eq!(words.iter().any(|e| label(e.spoken) == *p), p != "3-3", "{p}");
        assert!(words.iter().any(|e| label(e.citation) == *p), "{p}");
    }
}

/// Goes through every word of the packs that changes a tone.
#[test]
fn feedback_shows_dictionary_and_spoken_tones_for_every_word_that_changes() {
    let mut h = Host::with(list(1));
    let mut left: BTreeSet<String> = h.app().words.all.iter().filter(|e| e.citation != e.spoken).map(|e| e.w.clone()).collect();
    let all = left.clone();
    for c in ["一", "不"] {
        assert!(all.iter().any(|w| w.starts_with(c)));
    }
    assert!(all.len() >= 15, "{all:?}");
    rounds(&mut h, 40, |h, e| {
        let text = h.text();
        if let Some(rule) = e.rule {
            assert!(text.contains(&format!("Dictionary tones\n{}", label(e.citation))), "{}: {text}", e.w);
            assert!(text.contains(&format!("Spoken tones\n{}", label(e.spoken))), "{}: {text}", e.w);
            let why = match rule {
                Rule::ThirdThird => "A third tone before another third tone is spoken as tone 2.",
                Rule::Yi => "一 (one) is spoken with tone",
                Rule::Bu => "不 (not) is spoken with tone 2 before tone 4.",
            };
            assert!(text.contains(why), "{}: {text}", e.w);
            left.remove(&e.w);
        } else {
            assert!(text.contains(&format!("The tones are {}, as in the dictionary.", label(e.spoken))));
        }
        left.is_empty()
    });
}

#[test]
fn ni_hao_counts_as_spoken_2_3() {
    for (answer, right) in [([2, 3], true), ([3, 3], false)] {
        let mut h = Host::with(list(1));
        h.click("Start");
        // 你好 is in the first round of every learner.
        while h.app().entry().w != "你好" {
            let p = h.app().entry().spoken;
            pick(&mut h, p);
            h.key("Enter");
        }
        pick(&mut h, answer);
        assert_eq!(h.last().correct, Some(right));
        let d = h.last().detail.as_ref().unwrap();
        assert_eq!((d["expected"].as_str(), d["dictionary"].as_str()), (Some("2-3"), Some("3-3")));
        assert!(h.text().contains("Dictionary tones\n3-3") && h.text().contains("Spoken tones\n2-3"));
        assert!(h.text().contains("hello"));
        assert!(h.attr("pair-2-3", "class").unwrap().contains("right"));
    }
}

#[test]
fn a_round_has_ten_words_and_both_kinds_of_change() {
    for seed in 1..=10 {
        let mut c = list(1);
        c["seed"] = json!(seed);
        let mut h = Host::with(c);
        h.click("Start");
        let of: Vec<Entry> = h.app().trials.iter().map(|t| h.app().words.get(&t.w).unwrap().clone()).collect();
        assert_eq!(of.len(), ROUND);
        assert_eq!(of.iter().filter(|e| e.rule == Some(Rule::ThirdThird)).count(), 1);
        assert_eq!(of.iter().filter(|e| matches!(e.rule, Some(Rule::Yi | Rule::Bu))).count(), 1);
        assert!(of[..4].iter().all(|e| e.rule.is_none()), "the words that change come later");
        let plain: BTreeSet<Pair> = of.iter().filter(|e| e.rule.is_none()).map(|e| e.spoken).collect();
        assert_eq!(plain.len(), ROUND - 2, "every other word has a pair of its own");
        for w in h.app().trials.windows(2) {
            assert_ne!(w[0].speaker, w[1].speaker);
        }
    }
}

#[test]
fn two_number_keys_answer() {
    let mut h = Host::with(list(1));
    h.click("Start");
    let e = h.app().entry().clone();
    let other = e.spoken[0] % 4 + 1;
    h.key(&other.to_string());
    assert!(h.text().contains(&format!("First tone: {other}.")));
    assert_eq!((h.results().len(), h.app().first), (0, Some(other)));
    h.key("Backspace");
    assert_eq!(h.app().first, None);
    h.key(&e.spoken[0].to_string());
    h.key(&e.spoken[1].to_string());
    assert_eq!(h.last().correct, Some(true));
    // The arrow keys move through the grid.
    h.key("Enter");
    h.focus("pair-1-1");
    for (key, at) in [("ArrowRight", "1-2"), ("ArrowDown", "2-2"), ("ArrowLeft", "2-1"), ("ArrowLeft", "2-1"), ("ArrowUp", "1-1")] {
        h.key(key);
        assert_eq!(h.focused(), Some(format!("pair-{at}").as_str()));
    }
    h.key("Enter");
    assert_eq!(h.results().len(), 2);
}

#[test]
fn the_dictionary_tone_bends_into_the_spoken_tone() {
    let mut h = Host::with(list(1));
    h.click("Start");
    while h.app().entry().rule.is_none() {
        let p = h.app().entry().spoken;
        pick(&mut h, p);
        h.settle(2000.0);
        h.key("Enter");
    }
    let e = h.app().entry().clone();
    pick(&mut h, e.spoken);
    let start = |h: &Host| {
        let c = h.canvas("chart");
        c.ops.iter().find_map(|d| if let Draw::Line { ink: Ink::Ok, pts, .. } = d { Some(pts[10]) } else { None }).unwrap()
    };
    let (from, n) = (start(&h), h.canvas("chart").ops.len());
    h.settle(2000.0);
    assert_ne!(from, start(&h), "the curve has moved");
    assert_eq!(h.canvas("chart").ops.len(), n, "the dictionary tones stay in view");
}

#[test]
fn the_word_is_not_shown_before_the_answer() {
    let mut h = Host::with(list(1));
    h.click("Start");
    for _ in 0..ROUND {
        let e = h.app().entry().clone();
        assert!(!h.all_text().contains(&e.w) && !h.text().contains(&e.en));
        pick(&mut h, wrong(&e));
        assert!(h.text().contains(&e.w) && h.text().contains(&e.en));
        assert!(h.text().contains(&format!("Not this one. You chose {}.", label(wrong(&e)))));
        h.key("Enter");
        if h.state() == "feedback" {
            h.click_id("next");
        }
    }
    assert_eq!(h.state(), "done");
}

#[test]
fn only_recordings_are_played_and_the_speaker_is_named() {
    let mut h = Host::with(list(1));
    h.click("Start");
    for _ in 0..ROUND {
        let t = h.app().trial().clone();
        assert_eq!(h.played.last().unwrap().clips[0].url, t.url);
        assert!(h.shows(&format!("Recording: {}", t.speaker)));
        let p = h.app().entry().spoken;
        pick(&mut h, p);
        h.key("Enter");
    }
    // Words without a recording are never asked.
    let mut h = Host::with(recorded(12));
    h.click("Start");
    assert!(h.app().words.all.iter().all(|e| !e.audio.is_empty()) && h.app().words.all.len() <= 12);
}

#[test]
fn without_recordings_there_is_nothing_to_start() {
    let mut h = Host::new();
    assert!(h.shows("has a recording of a person yet"));
    assert!(!h.has_id("go"));
    h.key("Enter");
    assert!(h.state() == "idle" && h.played.is_empty() && h.errors().is_empty());
}

#[test]
fn a_reload_keeps_the_question() {
    let mut h = Host::with(list(1));
    h.click("Start");
    let p = h.app().entry().spoken;
    pick(&mut h, p);
    h.key("Enter");
    h.key("2");
    let before = (h.app().trials.clone(), h.app().first);
    h.reload();
    assert_eq!((h.app().trials.clone(), h.app().first), before);
    assert_eq!((h.state(), h.app().run.at()), ("choosing", 1));
    h.click("Play the word");
    assert_eq!(h.state(), "playing");
}

#[test]
fn weak_pairs_come_back_and_leave_room_for_new_ones() {
    let mut h = Host::with(list(1));
    h.click("Start");
    let mut missed = BTreeSet::new();
    for _ in 0..ROUND {
        let e = h.app().entry().clone();
        if e.rule.is_none() {
            missed.insert(e.w.clone());
        }
        pick(&mut h, wrong(&e));
        h.key("Enter");
    }
    h.key("Enter");
    let back = h.app().trials.iter().filter(|t| missed.contains(&t.w)).count();
    assert_eq!((h.app().trials.len(), back), (ROUND, 4));
}
