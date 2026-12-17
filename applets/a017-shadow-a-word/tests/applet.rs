use a017_shadow_a_word::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;
const RATE: f32 = 16_000.0;

/// A voice for `seconds`, with silence before and after it.
fn voice(seconds: f32) -> Vec<f32> {
    let n = |s: f32| (RATE * s) as usize;
    let mut v = vec![0.0; n(0.2)];
    v.extend((0..n(seconds)).map(|i| (i as f32 / RATE * std::f32::consts::TAU * 200.0).sin() * 0.3));
    v.extend(vec![0.0; n(0.5)]);
    v
}
/// Waits in small steps until the learner's turn has begun.
fn until_turn(h: &mut Host) {
    for _ in 0..600 {
        if matches!(h.state(), "recording" | "speaking") {
            return;
        }
        h.wait(20.0);
    }
    panic!("the turn never came: {}", h.state());
}
fn aloud(options: Value) -> Host {
    let mut o = options;
    o["record"] = json!(false);
    Host::with(json!({ "options": o }))
}

/// The first round needs no microphone, so a browser can repeat it to the end. The second one
/// records.
fn play(h: &mut Host) {
    h.click("Words");
    h.click("Sentences");
    h.click("Both");
    h.click("Record it");
    h.click("Only say it aloud");
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        until_turn(h);
        match n {
            0 => h.settle(8000.0),
            1 => h.key("Enter"),
            _ => h.click("I have said it"),
        }
        if n == 2 {
            h.click("Slow");
            h.click("Listen and repeat again");
            until_turn(h);
            h.click("I have said it");
            h.key("s");
        }
        if n == 3 {
            h.key(" ");
            h.settle(4000.0);
        }
        match n {
            0 => h.click("Not close"),
            1 => h.click("Nearly"),
            2 => h.click("Close"),
            _ => h.key("3"),
        }
        if n == 1 {
            h.click("Play the model");
            h.settle(4000.0);
            h.click("Next");
        } else {
            h.key("Enter");
        }
    }
    h.click("Practise again");
    until_turn(h);
    h.click("I have said it");
    h.key("3");
}

fn play_recording(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        until_turn(h);
        if n == 1 {
            h.click("Stop recording");
        }
        h.recorded(voice(0.9), RATE);
        h.settle(8000.0);
        if n == 0 {
            h.click("Play your voice");
            h.settle(3000.0);
        }
        h.key(if n % 3 == 1 { "2" } else { "3" });
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn a_round_with_recordings() {
    let mut h = Host::new();
    play_recording(&mut h);
    assert_eq!(h.state(), "done");
    assert_eq!(h.results().len(), 8);
    assert_eq!(h.completes().len(), 1);
    assert_eq!(h.last().detail.as_ref().unwrap()["mode"], "recorded");
    h.keep("play-recording");
}

/// Every word of the list and every sentence the applet uses.
#[test]
fn recording_starts_within_300_ms_after_the_model_ends() {
    let mut seen = 0;
    for what in ["words", "phrases"] {
        let mut h = Host::with(json!({ "options": { "rounds": 400, "what": what } }));
        h.strict = false;
        h.click("Start");
        for _ in 0..h.app().run.ids.len() {
            assert_eq!(h.state(), "playing");
            assert!(h.app().model.on);
            while h.app().model.on {
                h.wait(20.0);
            }
            // The model has ended within the last 20 ms.
            assert_eq!(h.state(), "recording");
            assert!(h.app().recorder.is_on());
            assert!(h.app().gap.unwrap() <= 300.0);
            h.recorded(voice(0.4), RATE);
            h.key("3");
            assert!(h.last().detail.as_ref().unwrap()["gapMs"].as_f64().unwrap() <= 300.0);
            h.key("Enter");
            seen += 1;
        }
    }
    assert!(seen > 350, "only {seen} items were tested");
}

/// The microphone is opened before the model speaks, so the question of the browser does not
/// fall into the learner's turn.
#[test]
fn the_microphone_is_opened_before_the_model_plays() {
    let mut h = Host::new();
    h.click("Start");
    assert!(h.is_recording(), "it was opened");
    assert_eq!(h.state(), "playing");
    assert!(!h.app().recorder.is_on(), "but nothing of the model is recorded");
    h.recorded(vec![], RATE);
    assert_eq!(h.state(), "playing", "the short recording that opened it belongs to no turn");
}

#[test]
fn the_learner_can_switch_between_model_and_own_recording() {
    let mut h = Host::new();
    h.click("Start");
    until_turn(&mut h);
    let models = h.played.len();
    h.recorded(voice(0.8), RATE);
    assert_eq!(h.state(), "playback");
    // First both in turn, without a press.
    assert_eq!((h.played.len(), h.played_back), (models + 1, 0));
    assert!(h.app().model.on);
    h.settle(6000.0);
    assert_eq!((h.played.len(), h.played_back), (models + 1, 1));
    // Then as often as the learner likes, also while the other one is playing.
    h.click("Play the model");
    assert!(h.app().model.on && !h.app().mine.on);
    h.wait(100.0);
    h.click("Play your voice");
    assert!(h.app().mine.on && !h.app().model.on);
    h.wait(100.0);
    h.click("Play the model");
    assert!(h.app().model.on && !h.app().mine.on);
    h.settle(4000.0);
    assert_eq!((h.played.len(), h.played_back), (models + 3, 2), "only what was pressed is played");
    // Also after the rating.
    h.click("Nearly");
    assert_eq!(h.state(), "rated");
    h.key("m");
    assert_eq!(h.played_back, 3);
}

/// Every sentence of the easiest level.
#[test]
fn whole_phrases_work() {
    let mut h = aloud(json!({ "rounds": 400, "what": "phrases" }));
    h.click("Start");
    let env = h.env();
    let all = h.app().run.ids.len();
    assert_eq!(all, h.app().phrases.len());
    assert!(all > 70);
    for _ in 0..all {
        let s = h.app().phrases.iter().find(|s| s.id == h.app().run.id()).cloned().unwrap();
        let clip = h.played.last().unwrap().clips[0].clone();
        assert_eq!(clip.text, ts_kit::packs::text(&s.t), "the whole sentence is played");
        let han = clip.text.chars().filter(|c| ts_kit::lang::script::is_han(*c)).count();
        assert_eq!(clip.syl.len(), han, "{}: every syllable has a sound", clip.text);
        // Tone changes run across the words of the phrase.
        let spoken: Vec<u8> = env.spoken(&s.t).iter().map(|s| s.spoken).collect();
        assert_eq!(clip.syl.iter().map(|s| s.1).collect::<Vec<_>>(), spoken);
        assert!(h.shows(&s.en));
        until_turn(&mut h);
        h.click("I have said it");
        h.key("3");
        assert_eq!(h.last().detail.as_ref().unwrap()["sentence"], json!(s.id));
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
}

#[test]
fn a_round_has_words_and_phrases() {
    let mut h = Host::new();
    h.click("Start");
    let n = h.app().items.iter().filter(|i| matches!(i, Item::Phrase(_))).count();
    assert_eq!((h.app().items.len(), n), (8, 4));
}

#[test]
fn without_a_microphone_it_goes_on() {
    let mut h = Host::new();
    h.click("Start");
    until_turn(&mut h);
    h.mic(Mic::Denied);
    assert_eq!(h.state(), "error");
    assert_eq!(h.errors()[0].code, ErrorCode::PermissionDenied);
    assert!(h.shows("Allow it for this page"));
    h.click("Go on without recording");
    until_turn(&mut h);
    assert_eq!(h.state(), "speaking");
    h.settle(8000.0);
    assert_eq!(h.state(), "playback", "the turn ends by itself");
    h.click("Close");
    assert_eq!(h.last().detail.as_ref().unwrap()["mode"], "aloud");
    h.key("Enter");
    until_turn(&mut h);
    assert_eq!(h.state(), "speaking", "it does not ask again");
}

#[test]
fn a_blocked_microphone_can_be_tried_again() {
    let mut h = Host::new();
    h.click("Start");
    until_turn(&mut h);
    h.mic(Mic::Unsupported("No microphone was found.".into()));
    assert!(h.shows("No microphone was found."));
    h.click("Try again");
    until_turn(&mut h);
    assert_eq!(h.state(), "recording");
}

#[test]
fn a_silent_recording_is_not_played() {
    let mut h = Host::new();
    h.click("Start");
    until_turn(&mut h);
    h.recorded(vec![0.0; 16_000], RATE);
    assert_eq!(h.state(), "playback");
    assert!(h.shows("Nothing can be heard"));
    h.settle(4000.0);
    assert_eq!(h.played_back, 0);
    h.click("Listen and repeat again");
    until_turn(&mut h);
    h.recorded(voice(0.5), RATE);
    assert!(!h.shows("Nothing can be heard"));
}

#[test]
fn the_recording_ends_after_a_pause() {
    let mut p = voice::Pause::default();
    let levels = [vec![0.01; 10], vec![0.5; 10], vec![0.02; 20]].concat();
    let end = levels.iter().enumerate().position(|(i, l)| p.hear(*l, i as f64 * 70.0, 800.0)).unwrap();
    assert!((30..=32).contains(&end), "{end}");
    let mut p = voice::Pause::default();
    assert!(!(0..99).any(|i| p.hear(0.01, f64::from(i) * 70.0, 800.0)));
}

#[test]
fn a_reload_comes_back_to_the_same_item() {
    let mut h = Host::new();
    h.click("Start");
    until_turn(&mut h);
    h.recorded(voice(0.5), RATE);
    h.click("Not close");
    h.reload();
    assert_eq!(h.state(), "rated");
    h.key("Enter");
    let id = h.app().run.id().to_string();
    h.reload();
    assert_eq!((h.state(), h.app().run.id()), ("ready", id.as_str()));
    h.key("Enter");
    until_turn(&mut h);
    assert_eq!(h.state(), "recording");
}

#[test]
fn every_state_has_its_name() {
    use Phase::*;
    for p in [Ready, Opening, Playing, Recording, Speaking, Playback, Blocked] {
        assert!(App::META.states.contains(&p.name()));
    }
}

#[test]
fn only_the_voice_is_kept_of_a_recording() {
    let mut s = voice(0.8);
    let n = s.len() as f32 / RATE;
    // A click just after the start and another sound two seconds later.
    s.splice(0..0, [vec![0.4; 160], vec![0.0; 16_000]].concat());
    s.extend([vec![0.0; 16_000], vec![0.05; 800]].concat());
    let r = Recording { rate: RATE, samples: Rc::new(s) };
    let t = a017_shadow_a_word::voice::trim(&r);
    assert!(t.seconds() > 0.85 && t.seconds() < n, "{}", t.seconds());
}
