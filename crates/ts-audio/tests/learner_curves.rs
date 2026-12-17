//! The whole path from sound to score and advice: a word is spoken by the synthesiser, heard by
//! the pitch tracker and compared with its model.

use ts_audio::contour::{describe, similarity, word};
use ts_audio::pitch::{Contour, Heard, hear};
use ts_audio::synth::{SYLLABLES, Voice, say, voice, voices};

const RATE: f32 = 24_000.0;

fn heard(x: &[f32], what: &str) -> Contour {
    match hear(x, RATE) {
        Heard::Voice(c) => c,
        other => panic!("{what}: {other:?}"),
    }
}

fn spoken(id: &str, w: &[(&str, u8)]) -> (Voice, Contour) {
    let v = voice(id).unwrap();
    (v, heard(&say(w, &v, RATE), &format!("{id} {w:?}")))
}

fn tones(w: &[(&str, u8)]) -> Vec<u8> {
    w.iter().map(|s| s.1).collect()
}

#[test]
fn breath_and_closures_do_not_spoil_a_correct_word() {
    // Breath after k and q, and the end of a vowel before a closure, look periodic for a few
    // frames. They must not become part of the curve.
    let cases: [(&str, &[(&str, u8)]); 9] = [
        ("deep", &[("li", 1), ("tong", 1)]),
        ("deep", &[("qu", 1), ("jia", 1)]),
        ("middle", &[("jia", 1), ("zi", 1)]),
        ("high", &[("qu", 3), ("jia", 1)]),
        ("quick", &[("he", 1), ("qu", 1)]),
        ("deep", &[("ku", 2)]),
        ("middle", &[("kai", 1)]),
        ("middle", &[("kuang", 3)]),
        ("quick", &[("ka", 4)]),
    ];
    for (id, w) in cases {
        let (v, c) = spoken(id, w);
        let low = c.pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        let high = c.pts.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
        assert!(high - low < v.range_semitones + 1.5, "{id} {w:?}: {low} to {high}");
        let s = similarity(&c, &word(&tones(w)));
        assert!(s > 0.75, "{id} {w:?}: {s}");
    }
}

#[test]
fn a_third_tone_is_not_accepted_as_a_second_tone() {
    // 買 for 埋, 好 for 毫, 五 for 無, and the other way round.
    for v in voices() {
        for s in ["mai", "hao", "wu"] {
            for (said, asked) in [(3, 2), (2, 3)] {
                let c = heard(&say(&[(s, said)], &v, RATE), s);
                let (d, own) = (describe(&c, &word(&[asked])), describe(&c, &word(&[said])));
                assert!(d.contains("it should"), "{} {s}{said}: {d}", v.id);
                assert_eq!(own, "Your tone has the right shape.", "{} {s}{said}", v.id);
                assert!(similarity(&c, &word(&[asked])) < 0.62, "{} {s}{said}", v.id);
            }
        }
    }
}

#[test]
fn a_quiet_microphone_keeps_the_first_syllable() {
    // 你好 after sandhi, with a peak of 0.03. The vowel i is much weaker than a.
    for v in voices() {
        let mut x = vec![0.0; 12_000];
        x.extend(say(&[("ni", 2), ("hao", 3)], &v, RATE));
        x.extend(vec![0.0; 12_000]);
        let loud = heard(&x, v.id);
        x.iter_mut().for_each(|s| *s *= 0.0375);
        let c = heard(&x, v.id);
        assert!((c.seconds - loud.seconds).abs() < 0.05, "{}", v.id);
        assert!(similarity(&c, &word(&[2, 3])) > 0.8, "{}", v.id);
    }
}

#[test]
fn every_syllable_carries_every_tone() {
    let all: Vec<&str> = SYLLABLES.split_whitespace().collect();
    let bad: Vec<String> = std::thread::scope(|scope| {
        let jobs: Vec<_> = voices()
            .into_iter()
            .enumerate()
            .map(|(k, v)| {
                let mine: Vec<&str> = all.iter().skip(k).step_by(6).copied().collect();
                scope.spawn(move || {
                    let mut bad = Vec::new();
                    for s in mine {
                        for t in 1..=4u8 {
                            let Heard::Voice(c) = hear(&say(&[(s, t)], &v, RATE), RATE) else {
                                bad.push(format!("{} {s}{t}: no voice", v.id));
                                continue;
                            };
                            let score = |t: u8| similarity(&c, &word(&[t]));
                            if (1..=4).any(|o| o != t && score(o) >= score(t)) || score(t) < 0.6 {
                                bad.push(format!("{} {s}{t}: {}", v.id, score(t)));
                            }
                        }
                    }
                    bad
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    let total = all.len() * 4;
    assert!(bad.len() * 200 <= total, "{} of {total}: {bad:?}", bad.len());
}

#[test]
fn voice_starts_later_after_an_aspirated_consonant() {
    // 怕 and 爸, 兔 and 度, 褲 and 故, 氣 and 記, 翅 and 治, 次 and 字.
    let start = |s: &str, v: &Voice| {
        let f = ts_audio::pitch::track(&say(&[(s, 4)], v, RATE), RATE, &Default::default());
        f.iter().find(|f| f.hz.is_some() && f.clarity > 0.9).map_or(0.0, |f| f.t)
    };
    for id in ["deep", "middle", "high", "soft"] {
        let v = voice(id).unwrap();
        for (with, without) in [("pa", "ba"), ("tu", "du"), ("ku", "gu"), ("qi", "ji"), ("chi", "zhi"), ("ci", "zi")] {
            let d = start(with, &v) - start(without, &v);
            assert!(d > 0.025, "{id} {with} {without}: {d}");
        }
    }
}
