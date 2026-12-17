use a013_tone_pair_drill::words::{Entry, Pair, ROUND, label};
use a013_tone_pair_drill::*;
use ts_kit::audio::synth;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::lang::sandhi::Rule;
use ts_kit::packs::SoundPack;
use ts_kit::prelude::*;

type Host = TestHost<App>;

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
            h.key("b");
            h.settle(5000.0);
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
    shared_checks::<App>(play);
}

#[test]
fn the_grid_covers_every_tone_pair_with_a_neutral_second_syllable() {
    let mut h = Host::new();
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
    let mut h = Host::new();
    let mut left: BTreeSet<String> = h.app().words.all.iter().filter(|e| e.citation != e.spoken).map(|e| e.w.clone()).collect();
    let all = left.clone();
    for c in ["一", "不"] {
        assert!(all.iter().any(|w| w.starts_with(c)));
    }
    assert!(all.len() > 15, "{all:?}");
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
        let mut h = Host::new();
        h.click("Start");
        // 你好 is in the first round of every learner.
        while h.app().entry().w != "你好" {
            let p = h.app().entry().spoken;
            pick(&mut h, p);
            h.key("Enter");
        }
        assert_eq!(h.played.last().unwrap().clips[0].syl, [("ni".to_string(), 2), ("hao".to_string(), 3)], "the voice says 2-3");
        pick(&mut h, answer);
        assert_eq!(h.last().correct, Some(right));
        let d = h.last().detail.as_ref().unwrap();
        assert_eq!((d["expected"].as_str(), d["dictionary"].as_str()), (Some("2-3"), Some("3-3")));
        assert!(h.text().contains("Dictionary tones\n3-3") && h.text().contains("Spoken tones\n2-3"));
        assert!(h.text().contains("hello"));
        assert!(h.attr("pair-2-3", "class").unwrap().contains("right"));
    }
}

/// The tones worked out by the rules are the ones written in the pack, for every word.
#[test]
fn spoken_tones_agree_with_the_pack() {
    let h = Host::new();
    let pack: SoundPack = h.env().pack("sounds").unwrap();
    for p in &pack.pairs {
        let e = h.app().words.get(&p.w).unwrap_or_else(|| panic!("{} is left out", p.w));
        assert_eq!((e.citation.to_vec(), e.spoken.to_vec()), (p.citation.clone(), p.spoken.clone()), "{}", p.w);
    }
    let list = h.env().words.iter().filter(|w| h.app().words.get(&w.w).is_some()).count();
    assert!(list > 150, "only {list} words of the list are used");
}

#[test]
fn a_round_has_ten_words_and_both_kinds_of_change() {
    for seed in 1..=10 {
        let mut h = Host::with(json!({ "seed": seed }));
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
    let mut h = Host::new();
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
    let mut h = Host::new();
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
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..ROUND {
        let e = h.app().entry().clone();
        assert!(!h.all_text().contains(&e.w) && !h.text().contains(&e.en));
        pick(&mut h, wrong(&e));
        assert!(h.text().contains(&e.w) && h.text().contains(&e.en));
        assert!(h.text().contains(&format!("Not this one. You chose {}.", label(wrong(&e)))));
        h.click("Hear both");
        let p = h.played.last().unwrap();
        let tones: Vec<Vec<u8>> = p.clips.iter().map(|c| c.syl.iter().map(|s| s.1).collect()).collect();
        assert_eq!(tones, [e.spoken.to_vec(), wrong(&e).to_vec()]);
        h.key("Enter");
        if h.state() == "feedback" {
            h.click_id("next");
        }
    }
    assert_eq!(h.state(), "done");
}

#[test]
fn computer_voices_are_labelled_and_recordings_are_used() {
    let mut h = Host::new();
    h.click("Start");
    let t = h.app().trial().clone();
    let Voice::Computer(n) = h.played[0].voice else { panic!("a computer voice was expected") };
    assert_eq!(synth::voices()[usize::from(n)].id, t.speaker);
    assert!(h.text().contains("Computer voice"));
    // Recordings of a host page: for a word of the sound pack, and for a word of the list.
    let mut h = Host::with(json!({
        "packs": { "tones": { "version": 1, "speakers": [{ "id": "p", "label": "Speaker 1", "kind": "recorded" }],
            "clips": [{ "id": "x", "speaker": "p", "w": "你好", "syl": ["ni", "hao"], "tones": [2, 3], "url": "/v/nihao.mp3" }] } },
        "vocab": { "version": 1, "source": "student", "items": [{ "id": "a", "hanzi": "老師", "gloss": "teacher",
            "audio": [{ "speaker": "Speaker 2", "url": "/v/laoshi.mp3" }] }] }
    }));
    let found = |h: &Host, w: &str| h.app().words.get(w).unwrap().recorded.clone();
    assert_eq!(found(&h, "你好"), [("Speaker 1".to_string(), "/v/nihao.mp3".to_string())]);
    assert_eq!(found(&h, "老師"), [("Speaker 2".to_string(), "/v/laoshi.mp3".to_string())]);
    h.click("Start");
    while h.app().entry().w != "你好" {
        let p = h.app().entry().spoken;
        pick(&mut h, p);
        h.key("Enter");
    }
    assert_eq!(h.played.last().unwrap().clips[0].url.as_deref(), Some("/v/nihao.mp3"));
    h.settle(2000.0);
    assert!(h.text().contains("Recording: Speaker 1"));
}

#[test]
fn a_reload_keeps_the_question() {
    let mut h = Host::new();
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
    let mut h = Host::new();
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
