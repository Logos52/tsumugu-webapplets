use a012_tone_id_drill::trials::{SPEAKERS, Trial};
use a012_tone_id_drill::*;
use ts_kit::host::{TestHost, recorded, shared_checks_with};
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
    shared_checks_with::<App>(recordings(4), play);
}

/// Some words of the list, each recorded by this many people.
fn recordings(speakers: usize) -> Value {
    const WORDS: &str = "書 湯 開 喝 茶 糖 十 學 水 買 紙 手 飯 賣 四 去 桌子 名字 爸爸 椅子 老師 今年 鉛筆 學校 電影 牛肉 考試 冰箱";
    let words: Vec<&str> = WORDS.split(' ').collect();
    let mut c = recorded(usize::MAX);
    let items = c["vocab"]["items"].as_array_mut().unwrap();
    items.retain(|w| words.contains(&w["hanzi"].as_str().unwrap()));
    assert_eq!(items.len(), words.len());
    for w in items {
        let silence = w["audio"][0]["url"].as_str().unwrap().to_string();
        let one = |s| json!({ "speaker": format!("Speaker {s}"), "url": format!("{silence}#{s}-{}", w["hanzi"].as_str().unwrap()) });
        w["audio"] = (1..=speakers).map(one).collect();
    }
    c
}
fn seeded(seed: u32) -> Host {
    let mut c = recordings(4);
    c["seed"] = json!(seed);
    Host::with(c)
}

#[test]
fn consecutive_trials_change_speaker() {
    let mut hosts: Vec<Host> = (1..=6).map(seeded).collect();
    hosts.push(Host::with(recordings(SPEAKERS)));
    for h in &mut hosts {
        let mut before = String::new();
        for _ in 0..3 {
            h.click_id(if h.state() == "idle" { "go" } else { "again" });
            assert_eq!(h.app().trials.len(), 12);
            for _ in 0..12 {
                let t = h.app().trial().clone();
                assert_ne!(t.speaker, before, "two trials in a row with the same speaker");
                before = t.speaker.clone();
                // What is played is this speaker's recording.
                let p = h.played.last().unwrap();
                assert!(p.clips[0].url == t.url && t.url.contains(&format!("#{}-{}", &t.speaker[8..], t.w)));
                answer(h, true);
                h.key("Enter");
            }
        }
    }
}

#[test]
fn fewer_than_three_speakers_shows_not_enough_voices() {
    for n in 1..SPEAKERS {
        let h = Host::with(recordings(n));
        assert_eq!(h.state(), "error");
        assert!(h.text().contains("There are not enough voices"), "{}", h.text());
        assert!(h.text().contains("at least 3 different people") && h.text().contains(&format!("has {n}.")), "{}", h.text());
        assert_eq!(h.errors().len(), 1);
        assert!(h.played.is_empty());
    }
    assert_eq!(Host::with(recordings(SPEAKERS)).state(), "idle");
}

#[test]
fn without_recordings_there_is_nothing_to_start() {
    for mut h in [Host::new(), Host::with(recordings(0))] {
        assert_eq!(h.state(), "idle");
        assert!(h.shows("No word of this list has a recording of a person yet"));
        assert!(!h.has_id("go"));
        h.key("Enter");
        assert!(h.state() == "idle" && h.played.is_empty() && h.errors().is_empty());
    }
}

#[test]
fn done_shows_accuracy_per_tone() {
    let mut h = Host::with(recordings(4));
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
fn the_speaker_is_named() {
    let mut h = Host::with(recordings(4));
    h.click("Start");
    for _ in 0..12 {
        let who = format!("Recording: {}", h.app().trial().speaker);
        assert!(h.shows(&who));
        answer(&mut h, true);
        assert!(h.shows(&who));
        h.key("Enter");
    }
}

#[test]
fn the_result_draws_the_tone_on_five_lines() {
    let mut h = Host::with(recordings(4));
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
    let mut h = Host::with(recordings(4));
    h.engine.still = true;
    h.click("Start");
    answer(&mut h, true);
    assert_eq!(len(&h), 21);
}

#[test]
fn every_recording_has_one_right_button() {
    let h = Host::with(recordings(4));
    let pool = &h.app().voices.pool;
    assert_eq!(pool.len(), 28 * 4);
    for t in pool {
        assert!((1..=5).contains(&t.tone()));
        assert_eq!(t.syls().len(), t.syl.len(), "{}", t.w);
        assert!(t.is_word() || t.tone() < 5, "a neutral syllable is never alone: {}", t.w);
    }
}

#[test]
fn a_word_does_not_give_the_neutral_tone_away() {
    for seed in 1..=20 {
        let mut h = seeded(seed);
        h.click("Start");
        let words: Vec<&Trial> = h.app().trials.iter().filter(|t| t.is_word()).collect();
        assert_eq!(words.len(), 4);
        assert_eq!(words.iter().filter(|t| t.tone() == 5).count(), 2);
        assert!(h.app().trials[..8].iter().all(|t| !t.is_word()), "syllables alone come first");
    }
}

#[test]
fn the_word_is_not_shown_before_the_answer() {
    let mut h = Host::with(recordings(4));
    h.click("Start");
    for _ in 0..12 {
        let t = h.app().trial().clone();
        let read = t.syls().last().unwrap().zhuyin();
        assert!(!h.all_text().contains(&t.w));
        assert!(!h.all_text().contains(&read));
        answer(&mut h, true);
        assert!(h.text().contains(&t.w) && h.text().contains(&t.en));
        h.key("Enter");
    }
}

/// The other tone is played only when the same speaker has recorded such a word, as with 買
/// and 賣 in this list.
#[test]
fn both_tones_are_played_by_the_same_speaker() {
    let mut pairs = 0;
    for seed in 1..=12 {
        let mut h = seeded(seed);
        h.click("Start");
        for _ in 0..12 {
            let t = h.app().trial().clone();
            let other = h.app().voices.pool.iter().find(|p| p.speaker == t.speaker && p.syl == t.syl && p.tones != t.tones && !p.is_word());
            let other = other.cloned();
            let chosen = other.as_ref().map_or(t.tone() % 5 + 1, Trial::tone);
            h.click_id(&format!("opt-{}", chosen - 1));
            assert_eq!(h.has_id("both"), other.is_some(), "{}", t.w);
            if let Some(o) = other {
                h.click("Hear both tones");
                let urls: Vec<&str> = h.played.last().unwrap().clips.iter().map(|c| c.url.as_str()).collect();
                assert_eq!(urls, [t.url.as_str(), o.url.as_str()]);
                pairs += 1;
            }
            h.click_id("next");
        }
    }
    assert!(pairs > 3, "only {pairs} pairs came up");
}

#[test]
fn weak_tones_come_more_often() {
    let mut h = Host::with(recordings(4));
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
    let mut h = Host::with(recordings(4));
    h.click("Start");
    h.key(" ");
    answer(&mut h, false);
    let (t, r) = (h.app().trial().clone(), h.last());
    let d = r.detail.as_ref().unwrap();
    assert_eq!((r.correct, r.error_type), (Some(false), Some(ErrorType::Tone)));
    assert_eq!((d["expected"].as_u64(), d["replays"].as_u64()), (Some(t.tone().into()), Some(1)));
    assert_eq!(d["speaker"], t.speaker);
    assert_eq!(r.skill(), Some(Skill::Tone));
}

#[test]
fn a_reload_keeps_the_question() {
    let mut h = Host::with(recordings(4));
    h.click("Start");
    answer(&mut h, true);
    h.key("Enter");
    let before = h.app().trials.clone();
    h.reload();
    assert_eq!((h.app().trials.clone(), h.app().run.at(), h.state()), (before, 1, "choosing"));
    h.click("Play the sound");
    assert_eq!(h.state(), "playing");
    // With another list the saved round does not fit any more.
    let file = h.export();
    let mut other = Host::new();
    other.import(&file);
    assert_eq!(other.state(), "idle");
}
