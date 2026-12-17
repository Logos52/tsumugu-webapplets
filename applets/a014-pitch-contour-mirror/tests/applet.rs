use a014_pitch_contour_mirror::chart::{self, Chart, Moving};
use a014_pitch_contour_mirror::voice::trim;
use a014_pitch_contour_mirror::*;
use ts_kit::audio::contour;
use ts_kit::audio::pitch::{self, Contour};
use ts_kit::host::{TestHost, recorded, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;
const RATE: f32 = 44_100.0;

/// What the microphone would hand over for this word: a short silence, a plain hum of this
/// pitch that follows the tones, a silence. It is a test signal and is never played.
fn hum(w: &Word, tones: Option<&[u8]>, hz: f32) -> Vec<f32> {
    let tones: Vec<u8> = spoken(w).iter().enumerate().map(|(i, t)| tones.map_or(*t, |v| v[i % v.len()])).collect();
    let model = contour::word(&tones);
    let long = RATE * 0.32 * tones.len() as f32;
    let mut turns = 0.0;
    let sound = (0..long as usize).map(|i| {
        let x = i as f32 / long;
        let Some(s) = model.iter().find(|s| (s.start..=s.end).contains(&x)) else { return 0.0 };
        let next = s.pts.iter().position(|p| p[0] >= x).unwrap_or(s.pts.len() - 1).max(1);
        let ([x0, y0], [x1, y1]) = (s.pts[next - 1], s.pts[next]);
        let level = y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
        turns += hz * ((level - 3.0) * 2.5 / 12.0).exp2() / RATE;
        let edge = ((x - s.start).min(s.end - x) * long / RATE / 0.01).clamp(0.0, 1.0);
        (1..=6).map(|k| (turns * k as f32 * std::f32::consts::TAU).sin() / k as f32).sum::<f32>() * 0.2 * edge
    });
    let mut out = vec![0.0; (RATE * 0.3) as usize];
    out.extend(sound.collect::<Vec<f32>>());
    out.extend(vec![0.0; (RATE * 0.4) as usize]);
    out
}
fn word(h: &Host) -> Word {
    let id = h.app().run.id().to_string();
    h.env().words.iter().find(|w| w.id == id).cloned().unwrap()
}
fn spoken(w: &Word) -> Vec<u8> {
    ts_kit::lang::sandhi::apply(&[(w.w.clone(), w.syl.clone())]).iter().map(|s| s.spoken).collect()
}
/// Records the word on the screen and waits for the result.
fn record(h: &mut Host, samples: Vec<f32>) {
    h.click_id("record");
    h.recorded(samples, RATE);
    h.wait(600.0);
}
fn record_well(h: &mut Host) {
    let s = hum(&word(h), None, 180.0);
    record(h, s);
}
fn noise(peak: f32, seconds: f32) -> Vec<f32> {
    let mut rng = Rng::new(3);
    (0..(RATE * seconds) as usize).map(|_| (rng.f64() as f32 * 2.0 - 1.0) * peak).collect()
}
/// The lines in the learner's colour.
fn learner_lines(c: &[Draw]) -> Vec<Vec<[f32; 2]>> {
    lines(c, Ink::Accent)
}
fn lines(c: &[Draw], want: Ink) -> Vec<Vec<[f32; 2]>> {
    c.iter()
        .filter_map(|o| match o {
            Draw::Line { pts, ink, .. } if *ink == want => Some(pts.to_vec()),
            _ => None,
        })
        .collect()
}

/// The first round needs no microphone, so a browser can repeat it to the end. The second one
/// records.
fn play(h: &mut Host) {
    h.click("One syllable");
    h.click("Two or more");
    h.click("Both");
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        if n == 0 {
            h.click("Skip this word");
        } else if n == 1 {
            h.key("n");
        } else {
            h.click_id("skip");
        }
    }
    h.key("Enter");
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        if n == 1 {
            h.key("Enter");
            h.recorded(vec![0.0; RATE as usize], RATE);
            h.settle(1000.0);
        }
        record_well(h);
        match n {
            0 => {
                h.click("Play your voice");
                h.settle(3000.0);
                h.click("Not yet");
            }
            1 => h.click("Yes"),
            _ => h.key("Enter"),
        }
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn both_lines_are_on_one_axis_within_two_seconds_of_stopping() {
    let mut h = Host::with(json!({ "options": { "rounds": 24 } }));
    h.click("Start");
    let pitches = [100.0, 125.0, 160.0, 200.0, 240.0, 280.0];
    for n in 0..24 {
        h.settle(4000.0);
        let s = hum(&word(&h), None, pitches[n % pitches.len()]);
        h.click_id("record");
        assert_eq!(h.state(), "recording");
        h.click("Stop recording");
        let real = std::time::Instant::now();
        let stopped = h.now;
        h.recorded(s, RATE);
        assert_eq!(h.state(), "analysing");
        while h.state() == "analysing" {
            h.wait(10.0);
        }
        assert_eq!(h.state(), "overlay", "{}", word(&h).w);
        h.settle(1000.0);
        assert!(h.now - stopped < 2000.0);
        assert!(real.elapsed().as_secs_f32() < 2.0, "measuring took {:?}", real.elapsed());
        let c = h.canvas("chart").ops;
        let (mine, model) = (learner_lines(&c), lines(&c, Ink::Faint));
        assert!(!mine.is_empty() && !model.is_empty());
        // The same left and right end, and the same five lines for both.
        let ends = |l: &[Vec<[f32; 2]>]| (l[0][0][0], l.last().unwrap().last().unwrap()[0]);
        let ((a, b), (c1, d)) = (ends(&mine), ends(&model));
        assert!((a - c1).abs() < 2.0 && (b - d).abs() < 2.0, "{a}..{b} over {c1}..{d}");
        assert!(mine.iter().chain(&model).flatten().all(|p| (0.0..=300.0).contains(&p[1])));
        h.click("Yes");
    }
}

/// Every word of the list that has a neutral tone.
#[test]
fn a_neutral_tone_is_drawn_as_a_short_segment() {
    let h = Host::new();
    let env = h.env();
    let mut seen = 0;
    for w in env.words.iter().filter(|w| w.tones().contains(&5)) {
        let tones = spoken(w);
        let n: Node<Msg> = Chart { word: &w.w, tones: &tones, heard: None, moving: Moving::Nothing }.view();
        let model = lines(&n.el().unwrap().canvas.as_ref().unwrap().ops, Ink::Faint);
        assert_eq!(model.len(), tones.len());
        let width = |l: &Vec<[f32; 2]>| l.last().unwrap()[0] - l[0][0];
        for (i, t) in tones.iter().enumerate().filter(|(_, t)| **t == 5) {
            for (j, _) in tones.iter().enumerate().filter(|(_, t)| **t != 5) {
                let share = width(&model[i]) / width(&model[j]);
                assert!((0.35..0.65).contains(&share), "{} tone {t}: {share}", w.w);
            }
            assert!(n.el().unwrap().get("aria-label").unwrap().contains("neutral tone, short and light"));
            seen += 1;
        }
    }
    assert!(seen > 25, "only {seen} words were tested");
    // The same on the screen.
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "a", "hanzi": "桌子", "zhuyin": "ㄓㄨㄛ ˙ㄗ", "gloss": "table" }
    ]}}));
    h.click("Start");
    let model = lines(&h.canvas("chart").ops, Ink::Faint);
    assert!(model[1].last().unwrap()[0] - model[1][0][0] < 0.6 * (model[0].last().unwrap()[0] - model[0][0][0]));
}

#[test]
fn silence_and_noise_show_too_quiet_and_no_line() {
    let mut h = Host::new();
    h.click("Start");
    let hum = (0..RATE as usize * 2).map(|i| (i as f32 * std::f32::consts::TAU * 50.0 / RATE).sin() * 0.0005).collect();
    for (name, s) in [
        ("silence", vec![0.0; RATE as usize * 2]),
        ("nothing", vec![]),
        ("a quiet room", noise(0.001, 2.0)),
        ("noise", noise(0.01, 2.0)),
        ("loud noise", noise(0.3, 2.0)),
        ("hum", hum),
    ] {
        record(&mut h, s);
        assert_eq!(h.state(), "too-quiet", "{name}");
        assert!(learner_lines(&h.canvas("chart").ops).is_empty(), "{name}");
        assert!(h.shows("record again"), "{name}");
        assert!(!h.has_id("yes"));
    }
    assert!(h.results().is_empty(), "a recording without a voice is no answer");
    // Trying again works, and a bad recording later removes the old line.
    record_well(&mut h);
    assert_eq!(h.state(), "overlay");
    assert!(!learner_lines(&h.canvas("chart").ops).is_empty());
    record(&mut h, noise(0.3, 1.0));
    assert_eq!(h.state(), "too-quiet");
    assert!(learner_lines(&h.canvas("chart").ops).is_empty());
}

/// Words from the whole list, said with their own tones and with other ones.
#[test]
fn the_hint_compares_the_lines_and_judges_no_tone() {
    let h = Host::new();
    let env = h.env();
    let mut hints = std::collections::BTreeSet::new();
    for (n, w) in env.words.iter().enumerate().filter(|(_, w)| w.syl.len() <= 4).step_by(4) {
        let model = contour::word(&spoken(w));
        let other = [(n / 4 % 4) as u8 + 1, (n / 16 % 4) as u8 + 1];
        for tones in [None, Some(&other[..])] {
            let s = hum(w, tones, if n % 8 == 0 { 125.0 } else { 220.0 });
            let pitch::Heard::Voice(c) = pitch::hear(&s, RATE) else { continue };
            hints.insert(chart::hint(&c, &model));
        }
    }
    assert!(hints.len() > 12, "{hints:#?}");
    for s in &hints {
        for bad in ["right", "wrong", "correct", "should", "mistake"] {
            assert!(!s.contains(bad), "{s}");
        }
        assert!(s.contains("model") || s == "The two lines have nearly the same shape.", "{s}");
    }
}

#[test]
fn without_a_recording_there_is_no_model_to_play() {
    let mut h = Host::new();
    h.click("Start");
    assert!(h.played.is_empty() && !h.has_id("model"));
    record_well(&mut h);
    assert!(!h.has_id("model") && h.has_id("mine"));
    let mut h = Host::with(recorded(60));
    h.click("Start");
    assert!(h.played.len() == 1 && h.has_id("model"));
}

#[test]
fn both_lines_can_be_heard_and_the_word_recorded_again() {
    let mut h = Host::with(recorded(60));
    h.click("Start");
    assert_eq!(h.state(), "ready");
    h.settle(3000.0);
    record_well(&mut h);
    h.key(" ");
    h.wait(10.0);
    let dots = |h: &Host| h.canvas("chart").ops.iter().filter(|o| matches!(o, Draw::Dot { .. })).count();
    assert!(dots(&h) > 0, "a dot follows the model");
    h.click("Play your voice");
    assert_eq!(h.played_back, 1);
    h.settle(4000.0);
    assert_eq!(dots(&h), 0);
    record_well(&mut h);
    assert_eq!(h.state(), "overlay");
    assert!(h.results().is_empty());
    h.click("Not yet");
    let r = h.last().clone();
    assert_eq!(h.results().len(), 1);
    assert_eq!(r.correct, Some(false));
    let d = r.detail.unwrap();
    assert_eq!((&d["tries"], &d["mode"], &d["skill"]), (&json!(2), &json!("self"), &json!("speak")));
    assert!(r.error_type.is_none(), "the curve alone names no mistake");
}

#[test]
fn a_blocked_microphone_leaves_the_models_to_look_at() {
    let mut h = Host::new();
    h.click("Start");
    h.click_id("record");
    h.mic(Mic::Denied);
    assert_eq!(h.state(), "error");
    assert_eq!(h.errors()[0].code, ErrorCode::PermissionDenied);
    assert!(h.shows("The microphone is blocked"));
    h.click("Next word");
    assert_eq!(h.state(), "ready");
    h.click_id("record");
    assert_eq!(h.state(), "recording", "the learner may have allowed it since");
}

#[test]
fn every_state_has_its_name() {
    for p in [Phase::Ready, Phase::Asking, Phase::Recording, Phase::Analysing, Phase::Overlay, Phase::Quiet { noise: true }, Phase::Blocked]
    {
        assert!(App::META.states.contains(&p.name()));
    }
    assert_eq!(Phase::Asking.name(), "asking-permission");
}

#[test]
fn the_recording_stops_after_a_pause() {
    let mut h = Host::new();
    h.click("Start");
    h.settle(3000.0);
    let mut p = voice::Pause::default();
    let levels = [vec![0.01; 20], vec![0.4; 8], vec![0.02; 12]].concat();
    let ended = levels.iter().enumerate().position(|(i, l)| p.hear(*l, i as f64 * 70.0));
    assert!(ended.is_some_and(|i| (38..=40).contains(&i)), "{ended:?}");
    let mut p = voice::Pause::default();
    assert!(!(0..60).any(|i| p.hear(0.01, f64::from(i) * 70.0)), "silence alone does not end it");
}

#[test]
fn a_changed_tone_is_explained() {
    let h = Host::new();
    let env = h.env();
    let mut seen = 0;
    for w in &env.words {
        let spoken = ts_kit::lang::sandhi::apply(&[(w.w.clone(), w.syl.clone())]);
        let changed = spoken.iter().any(|s| s.spoken != s.citation);
        assert_eq!(chart::change(&spoken).is_some(), changed, "{}", w.w);
        seen += usize::from(changed);
    }
    assert!(seen > 3);
}

#[test]
fn silence_is_cut_from_what_is_played_back() {
    let h = Host::new();
    let w = h.env().words[0].clone();
    let s = hum(&w, None, 125.0);
    let r = Recording { rate: RATE, samples: Rc::new(s) };
    let t = trim(&r);
    assert!(t.seconds() < r.seconds() - 0.3);
    let curve = |r: &Recording| match pitch::hear(&r.samples, RATE) {
        pitch::Heard::Voice(c) => c,
        _ => Contour::default(),
    };
    assert!((curve(&t).seconds - curve(&r).seconds).abs() < 0.03, "no voice is lost");
}

#[test]
fn a_reload_keeps_the_lines() {
    let mut h = Host::new();
    h.click("Start");
    record_well(&mut h);
    let before = learner_lines(&h.canvas("chart").ops);
    h.reload();
    assert_eq!(h.state(), "overlay");
    assert_eq!(learner_lines(&h.canvas("chart").ops), before);
    h.click("Yes");
    assert_eq!(h.results().len(), 1);
}
