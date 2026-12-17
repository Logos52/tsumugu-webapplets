use a012_tone_id_drill::trials::{Trial, VOICES};
use a012_tone_id_drill::*;
use ts_kit::audio::synth;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

/// Answers the question on the screen, rightly or with another tone.
fn answer(h: &mut Host, right: bool) {
    let t = h.app().trial().tone();
    let t = if right { t } else { t % 5 + 1 };
    h.click_id(&format!("opt-{}", t - 1));
}

fn round(h: &mut Host, right: impl Fn(usize) -> bool) {
    for n in 0..h.app().run.ids.len() {
        answer(h, right(n));
        h.key("Enter");
    }
}

/// Answers every question; every fourth one wrongly.
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        if n == 1 {
            h.key(" ");
            h.settle(3000.0);
            h.click("Play slowly");
            h.settle(3000.0);
        }
        if n % 4 == 2 {
            answer(h, false);
            h.settle(3000.0);
            h.key("b");
            h.settle(4000.0);
            h.click("Play the sound");
            h.settle(3000.0);
            h.click_id("next");
            continue;
        }
        let t = h.app().trial().tone();
        h.key(&t.to_string());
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

/// A sound pack of a host page: every speaker says two syllables with every tone.
fn recordings(speakers: usize) -> Value {
    let mut clips = vec![];
    for s in 0..speakers {
        for syl in ["ma", "tang"] {
            for t in 1..=4 {
                clips.push(json!({ "id": format!("{s}-{syl}{t}"), "speaker": format!("p{s}"), "syl": [syl], "tones": [t],
                    "url": format!("/voices/p{s}/{syl}{t}.mp3") }));
            }
        }
        clips.push(json!({ "id": format!("{s}-zhuozi"), "speaker": format!("p{s}"), "w": "桌子", "syl": ["zhuo", "zi"], "tones": [1, 5],
            "url": format!("/voices/p{s}/zhuozi.mp3") }));
    }
    let who: Vec<Value> =
        (0..speakers).map(|s| json!({ "id": format!("p{s}"), "label": format!("Speaker {}", s + 1), "kind": "recorded" })).collect();
    json!({ "packs": { "tones": { "version": 1, "speakers": who, "clips": clips } } })
}

#[test]
fn consecutive_trials_change_speaker() {
    let mut hosts: Vec<Host> = (1..=6).map(|seed| Host::with(json!({ "seed": seed }))).collect();
    hosts.push(Host::with(recordings(VOICES)));
    for h in &mut hosts {
        let mut before = String::new();
        for _ in 0..3 {
            h.click_id(if h.state() == "idle" { "go" } else { "again" });
            assert_eq!(h.app().trials.len(), 12);
            for _ in 0..12 {
                let t = h.app().trial().clone();
                assert_ne!(t.speaker, before, "two trials in a row with the same speaker");
                before = t.speaker.clone();
                // What is played is this speaker's voice.
                let p = h.played.last().unwrap();
                match &t.url {
                    Some(u) => assert!(p.clips[0].url.as_ref() == Some(u) && u.contains(&t.speaker)),
                    None => {
                        let Voice::Computer(n) = p.voice else { panic!("{:?}", p.voice) };
                        assert_eq!(synth::voices()[usize::from(n)].id, t.speaker);
                    }
                }
                answer(h, true);
                h.key("Enter");
            }
        }
    }
}

#[test]
fn fewer_than_three_speakers_shows_not_enough_voices() {
    for n in 0..VOICES {
        let h = Host::with(recordings(n));
        assert_eq!(h.state(), "error");
        assert!(h.text().contains("There are not enough voices"), "{}", h.text());
        assert!(h.text().contains("at least 3 different speakers") && h.text().contains(&format!("has {n}.")), "{}", h.text());
        assert_eq!(h.errors().len(), 1);
        assert!(h.played.is_empty());
    }
    assert_eq!(Host::with(recordings(VOICES)).state(), "idle");
    // Speakers that are named but have nothing to play do not count.
    let mut c = recordings(2);
    let names = c["packs"]["tones"]["speakers"].as_array_mut().unwrap();
    names.push(json!({ "id": "p9", "label": "Speaker 9", "kind": "recorded" }));
    assert_eq!(Host::with(c).state(), "error");
}

#[test]
fn done_shows_accuracy_per_tone() {
    let mut h = Host::new();
    h.click("Start");
    let mut want = [(0, 0); 5];
    for n in 0..12 {
        let t = usize::from(h.app().trial().tone()) - 1;
        let right = n % 3 != 0;
        want[t].0 += usize::from(right);
        want[t].1 += 1;
        answer(&mut h, right);
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
    let text = h.text_in("by-tone");
    for (i, (right, n)) in want.into_iter().enumerate() {
        assert!(n >= 2, "every tone comes at least twice");
        let line = format!("{}{right} of {n}", name(i as u8 + 1));
        assert!(text.lines().any(|l| l == line), "{line:?} is not in {text:?}");
        let sent = &h.completes()[0]["tones"][(i + 1).to_string()];
        assert_eq!(*sent, json!({ "right": right, "items": n }));
    }
}

#[test]
fn computer_voices_are_labelled() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..12 {
        let who = h.app().voices.speaker(&h.app().trial().speaker).unwrap().label.clone();
        assert!(who.starts_with("Computer voice"));
        assert!(h.text().contains(&who));
        answer(&mut h, true);
        assert!(h.text().contains(&who));
        h.key("Enter");
    }
}

#[test]
fn the_result_draws_the_tone_on_five_lines() {
    let mut h = Host::new();
    h.click("Start");
    assert!(!h.has_id("chart"));
    answer(&mut h, false);
    let count = |h: &Host, ink: Ink| h.canvas("chart").ops.iter().filter(|d| matches!(d, Draw::Line { ink: i, .. } if *i == ink)).count();
    let len =
        |h: &Host| h.canvas("chart").ops.iter().map(|d| if let Draw::Line { ink: Ink::Ok, pts, .. } = d { pts.len() } else { 0 }).sum();
    let (first, mut last): (usize, usize) = (len(&h), 0);
    assert_eq!(count(&h, Ink::Grid), 5);
    for _ in 0..30 {
        h.wait(20.0);
        assert!(len(&h) >= last, "the curve only grows");
        last = len(&h);
    }
    assert!(first < 3 && last == 21, "the curve is drawn from the left: {first} to {last} points");
    assert_eq!((count(&h, Ink::Ok), count(&h, Ink::Bad)), (1, 1), "the right tone and the chosen one");
    // Played again, the curve is drawn again.
    h.click("Play the sound");
    h.wait(100.0);
    assert!(len(&h) < 21);
    // Without movement it is there at once.
    let mut h = Host::new();
    h.engine.still = true;
    h.click("Start");
    answer(&mut h, true);
    assert_eq!(len(&h), 21);
}

/// Goes through everything the packs can play.
#[test]
fn every_sound_can_be_played_and_has_one_right_button() {
    let h = Host::new();
    let pool = &h.app().voices.pool;
    assert!(pool.len() > 800, "{}", pool.len());
    for t in pool {
        assert!((1..=5).contains(&t.tone()));
        assert_eq!(t.syls().len(), t.syl.len(), "{}", t.id);
        assert!(t.is_word() || t.tone() < 5, "a neutral syllable is never alone: {}", t.id);
        assert!(t.syl.iter().all(|s| synth::known(s)));
        assert!(t.w.is_empty() || !h.env().gloss(&Tok::new(&t.w)).is_empty(), "{} has no meaning", t.w);
    }
}

#[test]
fn a_word_does_not_give_the_neutral_tone_away() {
    for seed in 1..=20 {
        let mut h = Host::with(json!({ "seed": seed }));
        h.click("Start");
        let words: Vec<&Trial> = h.app().trials.iter().filter(|t| t.is_word()).collect();
        assert_eq!(words.len(), 4);
        assert_eq!(words.iter().filter(|t| t.tone() == 5).count(), 2);
        assert!(h.app().trials[..8].iter().all(|t| !t.is_word()), "syllables alone come first");
    }
}

#[test]
fn the_word_is_not_shown_before_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..12 {
        let t = h.app().trial().clone();
        let read = t.syls().last().unwrap().zhuyin();
        assert!(t.w.is_empty() || !h.all_text().contains(&t.w));
        assert!(!h.all_text().contains(&read));
        answer(&mut h, true);
        if t.w.is_empty() {
            assert!(h.text().contains(&read));
        } else {
            assert!(h.text().contains(&t.w) && h.text().contains(&h.env().gloss(&Tok::new(&t.w))));
        }
        h.key("Enter");
    }
}

#[test]
fn both_tones_are_played_by_the_same_voice() {
    let mut h = Host::new();
    h.click("Start");
    answer(&mut h, false);
    let (voice, t, chosen) = (h.played[0].voice, h.app().trial().clone(), h.app().chosen.unwrap());
    h.click("Hear both tones");
    let p = h.played.last().unwrap();
    assert_eq!(p.voice, voice);
    assert_eq!(p.clips.iter().map(|c| c.syl.last().unwrap().1).collect::<Vec<_>>(), [t.tone(), chosen]);
    // Recordings: the other tone is played only when this speaker recorded it.
    let mut h = Host::with(recordings(VOICES));
    h.click("Start");
    for _ in 0..12 {
        let t = h.app().trial().clone();
        answer(&mut h, false);
        let chosen = h.app().chosen.unwrap();
        assert_eq!(h.controls().contains(&"Hear both tones".to_string()), !t.is_word() && chosen < 5);
        h.settle(2000.0);
        assert!(h.text().contains("Recording: Speaker"));
        h.key("Enter");
    }
}

#[test]
fn weak_tones_come_more_often() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..12 {
        let right = h.app().trial().tone() != 3;
        answer(&mut h, right);
        h.key("Enter");
    }
    h.key("Enter");
    assert_eq!(h.app().trials.iter().filter(|t| t.tone() == 3).count(), 3);
    round(&mut h, |_| true);
    assert_eq!(h.state(), "done");
}

#[test]
fn results_name_the_tones() {
    let mut h = Host::new();
    h.click("Start");
    h.key(" ");
    answer(&mut h, false);
    let (t, r) = (h.app().trial().clone(), h.last());
    let d = r.detail.as_ref().unwrap();
    assert_eq!((r.correct, r.error_type), (Some(false), Some(ErrorType::Tone)));
    assert_eq!((d["expected"].as_u64(), d["replays"].as_u64()), (Some(t.tone().into()), Some(1)));
    assert_eq!(d["voice"], t.speaker);
    assert_eq!(r.skill(), Some(Skill::Tone));
}

#[test]
fn a_reload_keeps_the_question() {
    let mut h = Host::new();
    h.click("Start");
    answer(&mut h, true);
    h.key("Enter");
    let before = h.app().trials.clone();
    h.reload();
    assert_eq!((h.app().trials.clone(), h.app().run.at(), h.state()), (before, 1, "choosing"));
    h.click("Play the sound");
    assert_eq!(h.state(), "playing");
    // With another sound pack the saved round does not fit any more.
    let file = h.export();
    let mut other = Host::with(recordings(VOICES));
    other.import(&file);
    assert_eq!(other.state(), "idle");
}
