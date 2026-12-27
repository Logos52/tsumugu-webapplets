use a014_pitch_contour_mirror::chart;
use a014_pitch_contour_mirror::*;
use ts_kit::audio::contour;
use ts_kit::audio::pitch::{self, Contour};
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

const RATE: f32 = 44_100.0;

fn hum(tones: &[u8], hz: f32, loud: f32) -> Vec<f32> {
    let model = contour::word(tones);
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
        (1..=6).map(|k| (turns * k as f32 * std::f32::consts::TAU).sin() / k as f32).sum::<f32>() * loud * edge
    });
    let mut out = vec![0.0; (RATE * 0.3) as usize];
    out.extend(sound.collect::<Vec<f32>>());
    out.extend(vec![0.0; (RATE * 0.4) as usize]);
    out
}

fn record(h: &mut Host, samples: Vec<f32>) {
    h.click_id("record");
    assert_eq!(h.state(), "recording");
    h.recorded(samples, RATE);
}

fn say(h: &mut Host) {
    record(h, hum(&[4, 1], 180.0, 0.2));
    assert_eq!(h.state(), "comparing");
}

fn drawn(h: &Host, want: Ink) -> Vec<Vec<Pt>> {
    let line = |o: &Draw| match o {
        Draw::Line { pts, ink, .. } if *ink == want => Some(pts.to_vec()),
        _ => None,
    };
    h.canvas("chart").ops.iter().filter_map(line).collect()
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..ROUND {
        h.settle(3000.0);
        match n {
            0 => {
                h.click("Play the word");
                h.settle(3000.0);
                h.click("Next");
            }
            1 => h.key("n"),
            _ => h.click_id("next"),
        }
    }
    h.click("Practice again");
    h.settle(3000.0);
    h.click_id("next");
}

fn play_with_the_voice(h: &mut Host) {
    h.click("Start");
    for n in 0..ROUND {
        h.settle(3000.0);
        match n {
            0 => {
                record(h, vec![0.0; RATE as usize]);
                assert_eq!(h.state(), "quiet");
                say(h);
                h.settle(5000.0);
                h.click("Play your voice");
                h.settle(3000.0);
                h.click("Hear both");
                h.settle(5000.0);
                h.click("Next");
            }
            1 => h.click_id("next"),
            _ => {
                say(h);
                h.settle(5000.0);
                h.key("Enter");
            }
        }
    }
    let row = h.controls().into_iter().find(|c| c.ends_with(", then you")).unwrap();
    h.click(&row);
    h.settle(5000.0);
}

#[test]
fn a_round_with_the_microphone() {
    let mut h = Host::new();
    play_with_the_voice(&mut h);
    assert_eq!(h.state(), "done");
    assert!(h.errors().is_empty());
    h.check_screen();
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn going_on_without_a_recording_costs_nothing() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..ROUND {
        h.click_id("next");
    }
    assert_eq!(h.state(), "done");
    assert!(h.results().is_empty() && !h.is_recording());
    let said = h.text();
    for word in ["miss", "wrong", "again:", "look at again", "%"] {
        assert!(!said.contains(word), "{word} in {said}");
    }
    let mut spoken = Host::new();
    spoken.click("Start");
    for _ in 0..ROUND {
        say(&mut spoken);
        spoken.click_id("next");
    }
    assert!(spoken.results().is_empty(), "a recording is not an answer");
    assert!(said.contains("That was the last word") && spoken.text().contains("That was the last word"));
}

#[test]
fn after_a_recording_the_word_plays_and_then_the_voice() {
    let mut h = Host::new();
    h.click("Start");
    h.settle(3000.0);
    let before = h.played.len();
    say(&mut h);
    assert_eq!((h.played.len(), h.played_back), (before + 1, 0));
    h.settle(5000.0);
    assert_eq!((h.played.len(), h.played_back), (before + 1, 1));
    h.key("b");
    h.settle(5000.0);
    assert_eq!((h.played.len(), h.played_back), (before + 2, 2));
}

#[test]
fn the_line_of_the_voice_is_drawn_at_once_over_the_line_of_the_word() {
    let mut h = Host::new();
    h.click("Start");
    h.settle(3000.0);
    assert!(drawn(&h, Ink::Accent).is_empty() && !drawn(&h, Ink::Faint).is_empty());
    say(&mut h);
    let (word, yours) = (drawn(&h, Ink::Faint), drawn(&h, Ink::Accent));
    let ends = |l: &[Vec<Pt>]| (l[0][0][0], l[l.len() - 1].last().unwrap()[0]);
    assert!((ends(&word).0 - ends(&yours).0).abs() < 2.0 && (ends(&word).1 - ends(&yours).1).abs() < 2.0);
    h.click_id("next");
    assert!(drawn(&h, Ink::Accent).is_empty(), "the next word begins without a line");
}

#[test]
fn a_blocked_microphone_leaves_everything_else() {
    let mut h = Host::new();
    h.click("Start");
    h.click_id("record");
    h.mic(Mic::Denied);
    assert_eq!(h.state(), "ready");
    assert!(h.text().contains("No microphone here") && h.errors().is_empty());
    for _ in 0..ROUND {
        h.settle(3000.0);
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
}

#[test]
fn it_stops_by_itself_after_the_word() {
    let mut h = Host::new();
    h.click("Start");
    h.click_id("record");
    for l in [0.0, 0.4, 0.5, 0.4, 0.02] {
        h.mic(Mic::Level(l));
        h.wait(100.0);
    }
    assert_eq!(h.stopped_recording, 0);
    h.wait(800.0);
    h.mic(Mic::Level(0.0));
    assert_eq!(h.stopped_recording, 1);
}

#[test]
fn a_recording_that_ends_after_going_on_is_left_out() {
    let mut h = Host::new();
    h.click("Start");
    h.click_id("record");
    h.click_id("next");
    assert_eq!(h.state(), "ready");
    h.recorded(hum(&[1], 200.0, 0.2), RATE);
    assert_eq!(h.state(), "ready");
    assert!(h.app().takes.iter().all(Option::is_none));
}

#[test]
fn a_quiet_voice_is_made_louder() {
    let mut h = Host::new();
    h.click("Start");
    record(&mut h, hum(&[4], 180.0, 0.02));
    let peak = |r: &Recording| r.samples.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    let t = h.app().takes[0].clone().unwrap();
    assert!((0.35..=0.81).contains(&peak(&t.sound)), "{}", peak(&t.sound));
}

fn heard(tones: &[u8], hz: f32) -> Contour {
    match pitch::hear(&hum(tones, hz, 0.2), RATE) {
        pitch::Heard::Voice(c) => c,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_high_and_a_low_voice_with_the_same_tones_lie_on_each_other() {
    for tones in [&[1][..], &[2], &[4], &[4, 1], &[2, 4], &[1, 4]] {
        let word = heard(tones, 220.0);
        for hz in [110.0, 160.0, 280.0] {
            let yours = chart::beside(heard(tones, hz), &word);
            let far = yours.pts.iter().map(|p| {
                let near = word.pts.iter().min_by(|a, b| (a[0] - p[0]).abs().total_cmp(&(b[0] - p[0]).abs())).unwrap();
                (near[1] - p[1]).abs()
            });
            let far = far.sum::<f32>() / yours.pts.len() as f32;
            assert!(far < 0.8, "{tones:?} at {hz}: {far} semitones apart");
        }
    }
}

#[test]
fn a_first_tone_lies_high_and_a_third_tone_low() {
    for hz in [110.0f32, 220.0] {
        let middle = 12.0 * (hz / 100.0).log2();
        let mean = |tone: u8| {
            let c = chart::at_its_height(heard(&[tone], hz), middle);
            c.pts.iter().map(|p| p[1]).sum::<f32>() / c.pts.len() as f32
        };
        assert!(mean(1) > 2.0 && mean(3) < -1.0, "{hz}: {} and {}", mean(1), mean(3));
    }
}

#[test]
fn a_last_syllable_without_a_pitch_leaves_the_end_open() {
    let c = Contour { pts: vec![[0.0, 1.0], [0.5, 1.0], [1.0, 1.0]], start: 0.1, seconds: 0.3, ..Contour::default() };
    assert_eq!(chart::to_the_end(c.clone(), 0.5), c);
    let c = chart::to_the_end(c, 0.7);
    assert!((c.pts[2][0] - 0.5).abs() < 1e-3 && (c.seconds - 0.6).abs() < 1e-3, "{c:?}");
    assert_eq!(chart::parts(&c).len(), 1);
}

#[test]
fn a_line_is_open_where_there_is_no_voice() {
    let c = Contour {
        pts: (0..11).filter(|i| !(4..7).contains(i)).map(|i| [i as f32 / 10.0, 0.0]).collect(),
        gaps: vec![[0.3, 0.7]],
        ..Contour::default()
    };
    assert_eq!(chart::parts(&c).iter().map(Vec::len).collect::<Vec<_>>(), [4, 4]);
    assert_eq!(chart::parts(&chart::from_tones(&[1, 4])).len(), 2);
}

#[test]
fn every_lesson_has_two_rounds_of_words_whose_recording_has_the_right_tones() {
    let h = Host::new();
    let book: ts_kit::packs::BookPack = h.env().pack("book1").unwrap();
    for l in &book.lessons {
        let words = book::words(&h.env(), &book, l.lesson);
        let clear: Vec<&Word> = words.iter().filter(|w| clip(&h.env(), w).is_some()).collect();
        assert!(clear.len() >= 2 * ROUND, "lesson {}: {}", l.lesson, clear.len());
        let all: Vec<&str> = words.iter().filter(|w| clip(&h.env(), w).is_none()).map(|w| w.w.as_str()).collect();
        assert!(l.lesson != 1 || all.contains(&"人"), "the voice of 人 does not rise: {all:?}");
    }
}

fn hanzi(h: &Host) -> Vec<String> {
    h.app().words.iter().map(|w| w.w.clone()).collect()
}

#[test]
fn a_page_can_give_its_own_words() {
    let given = ["你好", "水", "雨傘", "蘋果", "牛奶", "水果", "咖啡", "電視", "老師"];
    let mut h = Host::with(json!({ "options": { "words": given } }));
    assert!(!h.has_id("words-from"), "no list to choose another lesson");
    assert!(given.iter().all(|w| {
        h.app().source.words(&h.env(), &h.env().pack("book1").unwrap(), 1).iter().any(|x| x.w == *w && clip(&h.env(), x).is_some())
    }));
    h.click("Start");
    let first = hanzi(&h);
    assert!(first.len() == ROUND && first.iter().all(|w| given.contains(&w.as_str())), "{first:?}");
    for _ in 0..ROUND {
        h.click_id("next");
    }
    assert!(h.state() == "done" && !h.has_id("words-from"));
    h.click("Practice again");
    assert!(given.iter().filter(|w| !first.contains(&w.to_string())).all(|w| hanzi(&h).contains(&w.to_string())));
}

#[test]
fn a_lesson_that_stays_leaves_the_other_page_alone() {
    let mut h = Host::with(json!({ "options": { "lesson": 11, "stay": true } }));
    assert!(!h.has_id("words-from"));
    h.click("Start");
    assert!(h.app().words.iter().all(|w| w.lesson.is_some_and(|l| l.lesson == 11)));
    let kept = h.app().save();
    assert_eq!((h.state(), &kept["page"], &kept["from"]), ("ready", &json!("lesson 11"), &json!(1)));
    let mut kept = kept;
    kept["from"] = json!(4);
    let h = Host::with_saved(&kept.to_string());
    assert_eq!((h.state(), h.app().source.lesson, h.app().source.chosen), ("idle", 4, 4));
}
