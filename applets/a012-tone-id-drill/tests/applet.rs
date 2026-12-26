use a012_tone_id_drill::trials::{Trial, VOICES};
use a012_tone_id_drill::*;
use std::collections::{BTreeMap, BTreeSet};
use ts_kit::host::{TestHost, list_of, shared_checks_with, unrecorded, walk};
use ts_kit::lang::sandhi;
use ts_kit::prelude::*;

type Host = TestHost<App>;

const ROUND: usize = 12;
const APPROVED: [&str; 4] = ["沈文", "白龍", "星野", "阮草"];
const NOT_APPROVED: [&str; 2] = ["阿迪", "金多恩"];

fn seeded(seed: u32) -> Host {
    Host::with(json!({ "seed": seed }))
}

fn only_voices(names: &[&str]) -> Value {
    list_of(usize::MAX, |w| w["audio"].as_array_mut().unwrap().retain(|a| names.contains(&a["speaker"].as_str().unwrap())))
}

fn only_words(words: &str) -> Value {
    let mut list = list_of(usize::MAX, |_| {});
    list["vocab"]["items"].as_array_mut().unwrap().retain(|w| words.split(' ').any(|x| w["hanzi"] == x));
    assert_eq!(list["vocab"]["items"].as_array().unwrap().len(), words.split(' ').count(), "a word of {words} is not in the list");
    list
}

fn press(h: &mut Host, tone: u8) {
    h.click_id(&format!("opt-{}", tone - 1));
}

fn answer(h: &mut Host, right: bool) {
    let is = h.app().trial().tone();
    press(h, if right { is } else { is % 5 + 1 });
}

fn finish(h: &mut Host, right: impl Fn(&Trial) -> bool) {
    while h.state() != "done" {
        let yes = right(h.app().trial());
        answer(h, yes);
        h.key("Enter");
    }
}

fn paired_tone(h: &Host) -> Option<u8> {
    let app = h.app();
    (1..=5).find(|tone| app.pair(app.trial(), *tone).is_some())
}

fn voice_of(h: &Host, url: &str) -> String {
    let env = h.env();
    let mut all = env.words.iter().flat_map(|w| &w.audio);
    all.find(|a| a.url == url).unwrap_or_else(|| panic!("no word has the recording {url}")).speaker.clone()
}

fn play(h: &mut Host) {
    h.click("Start");
    let mut compared = false;
    for n in 0..ROUND {
        h.settle(3000.0);
        if n == 1 {
            h.key(" ");
            h.settle(3000.0);
            h.click("Play the word");
            h.settle(3000.0);
            h.click("Play slowly");
            h.settle(3000.0);
        }
        match paired_tone(h).filter(|_| !compared) {
            Some(other) => {
                press(h, other);
                h.settle(3000.0);
                h.click("Hear both tones");
                h.settle(4000.0);
                h.click("Play the word");
                compared = true;
            }
            None if n == 4 || n == 9 => answer(h, false),
            None => {
                let is = h.app().trial().tone();
                h.key(&is.to_string());
            }
        }
        h.settle(3000.0);
        if n % 2 == 0 { h.click_id("next") } else { h.key("Enter") }
    }
    assert!(compared, "no word of this round has a partner in another tone");
    let row = h.controls().into_iter().find(|c| c.starts_with("Play ")).unwrap();
    h.click(&row);
    h.settle(3000.0);
    h.click("Practice again");
    for n in 0..ROUND {
        h.key(&(n % 5 + 1).to_string());
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks_with::<App>(json!({ "seed": 7 }), play);
}

#[test]
fn consecutive_trials_change_speaker() {
    for seed in 1..=20 {
        let mut h = seeded(seed);
        let mut before = String::new();
        let mut voices = BTreeSet::new();
        for round in 0..4 {
            h.click_id(if round == 0 { "go" } else { "again" });
            for _ in 0..ROUND {
                let said = h.played.last().unwrap().clips[0].clone();
                let t = h.app().trial().clone();
                assert_eq!((said.url.as_str(), said.text.as_str()), (t.url.as_str(), t.w.as_str()));
                let voice = voice_of(&h, &said.url);
                assert_eq!(voice, t.voice);
                assert!(h.shows(&format!("Voice: {voice}")), "{}", h.text());
                assert_ne!(voice, before, "seed {seed}, round {round}: two questions in a row with the same voice");
                voices.insert(voice.clone());
                before = voice;
                answer(&mut h, true);
                h.key("Enter");
            }
            assert_eq!(h.state(), "done");
            if round == 1 {
                h.reload();
            }
        }
        assert_eq!(voices, APPROVED.map(String::from).into());
    }
}

#[test]
fn the_voice_stays_the_same_inside_one_question() {
    let mut h = seeded(3);
    h.click("Start");
    for _ in 0..ROUND {
        let voice = h.app().trial().voice.clone();
        let from = h.played.len() - 1;
        h.click("Play the word");
        h.click("Play slowly");
        let other = paired_tone(&h).unwrap_or(1);
        press(&mut h, other);
        h.click("Play the word");
        if h.has_id("both") {
            h.click("Hear both tones");
        }
        assert!(h.played.len() >= from + 5);
        for clip in h.played[from..].iter().flat_map(|p| &p.clips) {
            assert_eq!(voice_of(&h, &clip.url), voice);
        }
        h.click_id("next");
    }
}

#[test]
fn fewer_than_three_speakers_shows_not_ready() {
    let few: [(&[&str], usize); 5] =
        [(&APPROVED[..1], 1), (&APPROVED[..2], 2), (&APPROVED[2..], 2), (&["沈文", "阿迪", "金多恩"], 1), (&NOT_APPROVED, 0)];
    for (voices, n) in few {
        let mut h = Host::with(only_voices(voices));
        assert_eq!(h.state(), "error", "{voices:?}");
        assert!(h.shows("There are not enough voices."), "{}", h.text());
        assert!(h.shows(&format!("with clear tones in at least 3 voices, and this word list has {n}.")), "{}", h.text());
        assert_eq!(h.errors().len(), 1);
        assert_eq!(h.errors()[0].code, ErrorCode::MissingPack);
        h.key("Enter");
        assert!(h.state() == "error" && h.played.is_empty());
    }
    let mut h = Host::with(only_voices(&APPROVED[1..]));
    assert_eq!((h.state(), APPROVED[1..].len()), ("idle", VOICES));
    h.click("Start");
    let mut before = String::new();
    for _ in 0..ROUND {
        assert_ne!(h.app().trial().voice, before);
        before = h.app().trial().voice.clone();
        answer(&mut h, true);
        h.key("Enter");
    }
}

#[test]
fn done_shows_accuracy_per_tone() {
    for seed in 1..=5 {
        let mut h = seeded(seed);
        h.click("Start");
        let mut want: BTreeMap<u8, (usize, usize)> = BTreeMap::new();
        for n in 0..ROUND {
            let right = n % 3 != 0;
            let of = want.entry(h.app().trial().tone()).or_default();
            *of = (of.0 + usize::from(right), of.1 + 1);
            answer(&mut h, right);
            h.key("Enter");
        }
        assert_eq!(h.state(), "done");
        assert!(h.shows("Right answers for each tone"));
        assert_eq!(want.len(), 5, "a round has every tone");
        let text = h.text_in("by-tone");
        let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
        for (line, (tone, (right, items))) in lines.iter().zip(&want) {
            assert!(*items >= 2, "every tone comes at least twice");
            let name = if *tone < 5 { format!("Tone {tone}") } else { "Neutral".to_string() };
            assert_eq!(*line, format!("{name}{right} of {items}"));
            assert_eq!(h.completes()[0]["tones"][tone.to_string()], json!({ "right": right, "items": items }));
        }
        assert_eq!(lines.len(), 5);
        assert_eq!(h.completes().len(), 1);
    }
}

#[test]
fn without_recordings_there_is_nothing_to_start() {
    let mut h = Host::with(unrecorded());
    assert_eq!(h.state(), "idle");
    assert!(h.shows("Nothing in this list has a recording yet"), "{}", h.text());
    assert!(!h.has_id("go"));
    h.key("Enter");
    h.key(" ");
    assert!(h.state() == "idle" && h.played.is_empty() && h.errors().is_empty());
}

#[test]
fn every_word_that_is_asked_has_one_clear_tone() {
    let h = Host::new();
    let env = h.env();
    let pool = &h.app().pool;
    assert_eq!(pool.iter().map(|t| t.voice.as_str()).collect::<BTreeSet<_>>(), APPROVED.into());
    for t in pool {
        let w = env.word(&t.w).unwrap();
        assert_eq!(w.w.chars().count(), t.syl.len());
        assert!(t.syl.len() == 2 || t.tone() < 5, "a neutral syllable is never alone: {}", t.w);
        assert_eq!(t.syl, w.syl);
        for s in sandhi::apply(&[(w.w.clone(), w.syl.clone())]) {
            assert_eq!(s.spoken, s.citation, "a tone of {} changes in speech", t.w);
        }
        for at in 0..w.syl.len() {
            for tone in (1..=4).filter(|tone| w.syl[at].tone < 5 && *tone != w.syl[at].tone) {
                let mut read = w.syl.clone();
                read[at].tone = tone;
                assert!(tone::is_wrong(w, &read), "{} is also said with {}", t.w, tone::name(tone));
            }
        }
    }
    let asked = |w: &str, voice: &str| pool.iter().any(|t| t.w == w && t.voice == voice);
    for never in "教 星期 研究 休息 認識 頭髮 浴室 教室 水果 你好 耳朵 學生 東西 太陽 爸爸 什麼".split(' ') {
        assert!(env.word(never).is_some(), "{never} is not in the list any more");
        assert!(APPROVED.iter().all(|voice| !asked(never, voice)), "{never}");
    }
    for (w, voice) in [("打", "星野"), ("家", "白龍"), ("杯子", "阮草")] {
        assert!(!asked(w, voice), "{w} is not clear in the voice {voice}");
        assert!(APPROVED.iter().filter(|v| **v != voice).all(|v| asked(w, v)), "{w}");
    }
    for (syllables, tone) in (1..=2).flat_map(|n| (1..=5).map(move |t| (n, t))).filter(|of| *of != (1, 5)) {
        let of = || pool.iter().filter(|t| t.syl.len() == syllables && t.tone() == tone);
        let (words, voices) = (of().map(|t| &t.w).collect::<BTreeSet<_>>().len(), of().map(|t| &t.voice).collect::<BTreeSet<_>>().len());
        assert!(words >= 12, "only {words} words of {syllables} syllables end in tone {tone}");
        assert!(voices >= VOICES, "only {voices} voices say words of {syllables} syllables that end in tone {tone}");
    }
}

#[test]
fn a_list_without_a_fitting_word_says_so() {
    for words in ["爸爸 朋友 水果", "我 你"] {
        let mut h = Host::with(only_words(words));
        assert_eq!(h.state(), "idle");
        assert!(h.shows("No word in this list can be asked here."), "{}", h.text());
        assert!(!h.has_id("go"));
        h.key("Enter");
        assert!(h.state() == "idle" && h.played.is_empty() && h.errors().is_empty());
    }
}

#[test]
fn words_of_one_syllable_come_first() {
    for seed in 1..=20 {
        let mut h = seeded(seed);
        for id in ["go", "again"] {
            h.click_id(id);
            let of = h.app().trials.clone();
            assert_eq!(of.iter().map(|t| t.syl.len()).collect::<Vec<_>>(), [1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2]);
            for tone in 1..=4 {
                assert_eq!(of[..8].iter().filter(|t| t.tone() == tone).count(), 2);
            }
            assert_eq!(of[8..].iter().filter(|t| t.tone() == 5).count(), 2, "a word of two syllables may have any last tone");
            let syllables: BTreeSet<Vec<&str>> = of.iter().map(|t| t.syl.iter().map(|s| s.base.as_str()).collect()).collect();
            assert_eq!(syllables.len(), ROUND, "every question has other syllables");
            finish(&mut h, |_| true);
        }
    }
}

#[test]
fn the_question_is_about_the_last_syllable() {
    let mut h = seeded(5);
    h.click("Start");
    for n in 0..ROUND {
        let t = h.app().trial().clone();
        let two = "Which tone does the second syllable have?";
        assert_eq!((h.shows("Which tone do you hear?"), h.shows(two)), (n < 8, n >= 8));
        press(&mut h, t.syl.last().unwrap().tone);
        assert_eq!(h.last().correct, Some(true));
        h.key("Enter");
    }
}

#[test]
fn nothing_shows_the_word_before_the_answer() {
    let mut h = seeded(2);
    h.click("Start");
    for _ in 0..ROUND {
        let t = h.app().trial().clone();
        let page = format!("{:?}", (h.all_text(), h.controls()));
        let read = t.syl.last().unwrap();
        for part in [&t.w, &t.en, &read.zhuyin(), &read.pinyin()] {
            assert!(read.tone == 5 || !page.contains(part.as_str()), "{part} is in {page}");
        }
        assert!(!h.has_id("chart"));
        answer(&mut h, true);
        assert!(h.shows(&t.w) && h.shows(&t.en));
        h.key("Enter");
    }
}

#[test]
fn both_tones_are_said_by_the_same_voice() {
    let mut pairs = BTreeSet::new();
    for seed in 1..=30 {
        let mut h = seeded(seed);
        h.click("Start");
        for _ in 0..ROUND {
            let t = h.app().trial().clone();
            let other = paired_tone(&h);
            press(&mut h, other.unwrap_or(t.tone() % 5 + 1));
            assert_eq!(h.has_id("both"), other.is_some(), "{}", t.w);
            if let Some(tone) = other {
                h.click("Hear both tones");
                let clips = &h.played.last().unwrap().clips;
                assert_eq!((clips.len(), &clips[0].url), (2, &t.url));
                let o = h.app().pool.iter().find(|o| o.url == clips[1].url).unwrap();
                assert_eq!((&o.voice, o.tone(), &o.syl), (&t.voice, tone, &t.with_last(tone)));
                pairs.insert(t.w.clone());
            }
            h.click_id("next");
        }
        assert!(h.not_preloaded.is_empty(), "{:?}", h.not_preloaded);
    }
    assert!(pairs.len() > 10, "only {pairs:?}");
}

#[test]
fn a_second_round_needs_no_connection() {
    for seed in 1..=40 {
        let mut h = seeded(seed);
        h.online(false);
        let mut before = String::new();
        for id in ["go", "again", "again"] {
            h.click_id(id);
            assert_eq!(h.app().trials.len(), ROUND, "seed {seed}");
            while h.state() != "done" {
                assert_ne!(h.app().trial().voice, before);
                before = h.app().trial().voice.clone();
                answer(&mut h, true);
                h.click("Play the word");
                h.key("Enter");
            }
        }
        assert!(h.not_preloaded.is_empty(), "seed {seed}: {:?}", h.not_preloaded);
    }
}

#[test]
fn without_a_connection_and_without_recordings_the_first_screen_says_so() {
    let mut h = seeded(1);
    h.click("Start");
    finish(&mut h, |_| true);
    h.online(false);
    h.reload();
    assert_eq!(h.state(), "done");
    h.click("Practice again");
    assert_eq!(h.state(), "idle");
    assert!(h.shows("There is no connection, and no recording has been loaded yet."), "{}", h.text());
    h.online(true);
    h.click("Start");
    assert_eq!((h.state(), h.app().trials.len()), ("playing", ROUND));
}

fn points(h: &Host, ink: Ink) -> usize {
    let ops = h.canvas("chart").ops;
    ops.iter().map(|d| if let Draw::Line { ink: i, pts, .. } = d { if *i == ink { pts.len() } else { 0 } } else { 0 }).sum()
}

fn drawn_now(h: &mut Host, ink: Ink, all: usize) {
    let mut last = 0;
    for _ in 0..25 {
        h.wait(20.0);
        assert!(points(h, ink) >= last, "the line only grows");
        last = points(h, ink);
    }
    assert_eq!(last, all, "the line is complete after half a second");
    assert!(!h.app().animating());
}

#[test]
fn the_tone_is_drawn_while_the_voice_says_it() {
    let all = 21;
    let mut h = seeded(1);
    h.click("Start");
    let is = h.app().trial().tone();
    press(&mut h, is % 4 + 1);
    let wait = f64::from(h.played.last().unwrap().wait);
    assert!(wait > 0.0, "the voice waits until the sound for a wrong answer is over");
    h.wait(wait + 20.0);
    assert_eq!((points(&h, Ink::Ok), points(&h, Ink::Bad)), (0, all), "before the voice only the tone that the learner chose");
    drawn_now(&mut h, Ink::Ok, all);
    h.key("p");
    h.wait(120.0);
    assert!(points(&h, Ink::Ok) < all, "it is drawn again with every play");
    drawn_now(&mut h, Ink::Ok, all);
    assert_eq!(points(&h, Ink::Bad), all);

    let mut h = Host::new();
    h.engine.still = true;
    h.click("Start");
    answer(&mut h, true);
    assert_eq!((points(&h, Ink::Ok), points(&h, Ink::Bad)), (all, 0));
    assert!(!h.app().animating());
}

#[test]
fn both_tones_are_drawn_one_after_the_other() {
    let mut h = Host::new();
    h.click("Start");
    let tone = loop {
        if let Some(tone) = paired_tone(&h) {
            break tone;
        }
        answer(&mut h, true);
        h.key("Enter");
    };
    press(&mut h, tone);
    h.settle(3000.0);
    h.click("Hear both tones");
    h.wait(100.0);
    assert!(points(&h, Ink::Ok) < 21 && points(&h, Ink::Bad) == 21);
    while h.app().speaker.clip == 0 {
        h.wait(20.0);
    }
    assert!(points(&h, Ink::Ok) == 21 && points(&h, Ink::Bad) < 21);
    drawn_now(&mut h, Ink::Bad, 21);
}

#[test]
fn a_recording_that_fails_shows_the_tone_and_says_so() {
    let mut h = seeded(1);
    h.click("Start");
    h.msg(Msg::Sound(Sound::Failed("no file".into())));
    assert_eq!(h.state(), "choosing");
    assert!(h.shows("The sound could not be played. Press the button to try again."));
    answer(&mut h, true);
    assert_eq!(points(&h, Ink::Ok), 0);
    h.msg(Msg::Sound(Sound::Failed("no file".into())));
    assert_eq!(points(&h, Ink::Ok), 21);
    assert!(h.shows("The sound could not be played. Press the button to try again."));
}

#[test]
fn weak_tones_come_back_more_often() {
    for weak in 1..=4 {
        let mut h = seeded(u32::from(weak));
        h.click("Start");
        finish(&mut h, |t| t.tone() != weak);
        h.click("Practice again");
        assert_eq!(h.app().trials.iter().filter(|t| t.tone() == weak).count(), 3);
    }
}

#[test]
fn a_result_names_the_tones_and_the_voice() {
    let mut h = seeded(1);
    h.click("Start");
    h.key(" ");
    h.key("s");
    let t = h.app().trial().clone();
    answer(&mut h, false);
    let r = h.last();
    let d = r.detail.as_ref().unwrap();
    assert_eq!((r.correct, r.error_type, r.skill()), (Some(false), Some(ErrorType::Tone), Some(Skill::Tone)));
    assert_eq!((&d["word"], &d["voice"]), (&json!(t.w), &json!(t.voice)));
    assert_eq!((&d["expected"], &d["chosen"], &d["replays"]), (&json!(t.tone()), &json!(t.tone() % 5 + 1), &json!(2)));
    h.key("Enter");
    answer(&mut h, true);
    assert_eq!((h.last().correct, h.last().error_type), (Some(true), None));
    assert_eq!(h.last().detail.as_ref().unwrap()["replays"], 0);
}

#[test]
fn after_an_answer_the_focus_is_on_next() {
    let mut h = seeded(7);
    h.click("Start");
    answer(&mut h, true);
    assert_eq!(h.focused(), Some("next"));
    h.key("Enter");
    assert_eq!(h.state(), "playing");
    assert_eq!(h.focused(), Some("ts-stage"));
    h.key("2");
    assert_eq!(h.focused(), Some("next"));
}

#[test]
fn a_reload_keeps_the_question() {
    let mut h = seeded(1);
    h.click("Start");
    answer(&mut h, false);
    let before = h.app().trials.clone();
    h.reload();
    assert_eq!((h.state(), h.app().run.at()), ("feedback", 0));
    h.key("Enter");
    h.reload();
    assert_eq!((h.app().trials.clone(), h.app().run.at(), h.state()), (before, 1, "choosing"));
    h.key(" ");
    assert_eq!(h.state(), "playing");
    assert!(h.not_preloaded.is_empty());
}

#[test]
fn a_short_list_gives_a_short_round() {
    for (words, items) in [("搭", 1), ("搭 打 杯子 公園 飯", 5)] {
        (1..=6).for_each(|seed| walk::<App>("a short list of words that can be asked", only_words(words), seed));
        let mut h = Host::with(only_words(words));
        let mut before = String::new();
        for id in ["go", "again", "again"] {
            h.click_id(id);
            assert_eq!(h.app().trials.len(), items);
            assert_ne!(h.app().trial().voice, before);
            before = h.app().trials.last().unwrap().voice.clone();
            finish(&mut h, |_| true);
        }
        assert_eq!(h.completes().len(), 3);
    }
}
