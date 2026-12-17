//! Measures the synthesiser from the outside: pitch, friction, formants and nasal endings
//! are read back from the finished sound.

use ts_audio::contour;
use ts_audio::pitch::{Heard, hear};
use ts_audio::synth::{SYLLABLES, Voice, known, say, voices, vowel_formants};

/// 30 syllables that cover every initial and every kind of final.
const SET: [&str; 30] = [
    "ma", "shi", "ni", "hao", "xue", "zhong", "guo", "ren", "chi", "fan", "che", "qu", "lü", "er", "san", "si", "wu", "jiu", "bei", "tai",
    "wan", "ying", "yu", "zai", "cong", "dian", "ping", "ke", "wang", "xiong",
];

/// Tells the tone from the pitch curve with a few thresholds, in shares of the voice's range.
fn classify(pts: &[[f32; 2]], range: f32) -> u8 {
    let y: Vec<f32> = pts.iter().map(|p| p[1] / range).collect();
    let n = y.len();
    let k = (n / 10).max(1);
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let (a, b) = (mean(&y[..k]), mean(&y[n - k..]));
    let low = y.iter().copied().fold(f32::INFINITY, f32::min);
    if a - b > 0.5 {
        4
    } else if a - low > 0.12 && b - low > 0.3 {
        3
    } else if b - a > 0.25 {
        2
    } else if (a - b).abs() < 0.15 {
        1
    } else {
        0
    }
}

#[test]
fn pitch_tracking_recovers_the_tone() {
    let jobs: Vec<_> = voices()
        .into_iter()
        .map(|v| {
            std::thread::spawn(move || {
                let mut bad = Vec::new();
                for s in SET {
                    for t in 1..=4u8 {
                        let got = match hear(&say(&[(s, t)], &v, 24_000.0), 24_000.0) {
                            Heard::Voice(c) => classify(&c.pts, v.range_semitones),
                            _ => 9,
                        };
                        if got != t {
                            bad.push(format!("{} {s}{t} heard as {got}", v.id));
                        }
                    }
                }
                bad
            })
        })
        .collect();
    let bad: Vec<String> = jobs.into_iter().flat_map(|j| j.join().unwrap()).collect();
    let total = 6 * 30 * 4;
    println!("{} of {total} right; {bad:?}", total - bad.len());
    assert!(bad.len() * 100 <= total * 2, "{} wrong: {bad:?}", bad.len());
}

#[test]
fn a_synthetic_word_matches_its_own_model_best() {
    // 學校, 老師, 朋友, 再見, 你好 (after sandhi).
    let words: [[(&str, u8); 2]; 5] = [
        [("xue", 2), ("xiao", 4)],
        [("lao", 3), ("shi", 1)],
        [("peng", 2), ("you", 5)],
        [("zai", 4), ("jian", 4)],
        [("ni", 2), ("hao", 3)],
    ];
    for v in voices() {
        for w in &words {
            let Heard::Voice(c) = hear(&say(w, &v, 24_000.0), 24_000.0) else { panic!("{} {w:?}", v.id) };
            let tones = [w[0].1, w[1].1];
            let own = contour::similarity(&c, &contour::word(&tones));
            assert!(own > 0.7, "{} {w:?} {own}", v.id);
            assert_eq!(contour::describe(&c, &contour::word(&tones)), "Your tones have the right shapes.", "{} {w:?}", v.id);
            for a in 1..=4 {
                for b in 1..=4 {
                    if [a, b] != tones && tones[1] != 5 {
                        let other = contour::similarity(&c, &contour::word(&[a, b]));
                        assert!(other < own, "{} {w:?}: {a}{b} gives {other}, own gives {own}", v.id);
                    }
                }
            }
        }
    }
}

#[test]
fn advice_on_a_spoken_word_names_the_wrong_syllable() {
    // 今天 said with a rising second syllable.
    for v in voices() {
        let Heard::Voice(c) = hear(&say(&[("jin", 1), ("tian", 2)], &v, 24_000.0), 24_000.0) else { panic!("{}", v.id) };
        assert_eq!(
            contour::describe(&c, &contour::word(&[1, 1])),
            "Your second syllable rises; it should stay high and level.",
            "{}",
            v.id
        );
    }
}

// ---------------------------------------------------------------- spectra

/// Power at each of `count` frequencies from 0 to half the rate, averaged over short frames.
fn power(x: &[f32], count: usize) -> Vec<f64> {
    let size = 1024.min(x.len());
    let mut out = vec![0.0; count];
    for w in x.windows(size).step_by(size / 2) {
        for (k, o) in out.iter_mut().enumerate() {
            let step = std::f64::consts::PI * k as f64 / count as f64;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, s) in w.iter().enumerate() {
                let hann = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / size as f64).cos();
                let (sn, cs) = (step * i as f64).sin_cos();
                re += f64::from(*s) * hann * cs;
                im += f64::from(*s) * hann * sn;
            }
            *o += re * re + im * im;
        }
    }
    out
}

fn centre(x: &[f32], rate: f32) -> f64 {
    let p = power(x, 256);
    let hz = |k: usize| k as f64 * f64::from(rate) / 2.0 / 256.0;
    p.iter().enumerate().map(|(k, v)| hz(k) * v).sum::<f64>() / p.iter().sum::<f64>()
}

fn cut(x: &[f32], rate: f32, a: f32, b: f32) -> &[f32] {
    &x[(a * rate) as usize..((b * rate) as usize).min(x.len())]
}

#[test]
fn friction_centres_are_in_order() {
    let rate = 48_000.0;
    for v in voices() {
        let c = |s: &str| centre(cut(&say(&[(s, 1)], &v, rate), rate, 0.03, 0.09), rate);
        let (s, x, sh) = (c("si"), c("xi"), c("shi"));
        println!("{}: s {s:.0} x {x:.0} sh {sh:.0}", v.id);
        assert!(s > sh + 1000.0, "{}", v.id);
        assert!(sh + 300.0 < x && x + 300.0 < s, "{}", v.id);
        assert!((6000.0..8200.0).contains(&s), "{} {s}", v.id);
    }
}

// ---------------------------------------------------------------- formants by linear prediction

/// Keeps every fourth sample after a low-pass filter: 48000 to 12000 Hz.
fn quarter(x: &[f32]) -> Vec<f64> {
    let taps: Vec<f64> = (-32..=32)
        .map(|i| {
            let t = f64::from(i);
            let s = if i == 0 { 0.21 } else { (std::f64::consts::PI * 0.21 * t).sin() / (std::f64::consts::PI * t) };
            s * (0.5 + 0.5 * (std::f64::consts::PI * t / 33.0).cos())
        })
        .collect();
    x.windows(65).step_by(4).map(|w| w.iter().zip(&taps).map(|(a, b)| f64::from(*a) * b).sum()).collect()
}

/// Solves a small linear system by elimination.
fn solve(mut m: Vec<Vec<f64>>) -> Vec<f64> {
    let n = m.len();
    for c in 0..n {
        let p = (c..n).max_by(|a, b| m[*a][c].abs().total_cmp(&m[*b][c].abs())).unwrap();
        m.swap(c, p);
        for r in 0..n {
            if r != c {
                let k = m[r][c] / m[c][c];
                for j in c..=n {
                    m[r][j] -= k * m[c][j];
                }
            }
        }
    }
    (0..n).map(|i| m[i][n] / m[i][i]).collect()
}

/// Resonances (hertz, bandwidth) in rising order: covariance linear prediction, then the roots
/// of the predictor. The covariance method needs no window and is exact for a sum of decaying
/// resonances, which suits a source that is zero while the vocal folds are closed.
fn resonances(x: &[f64], rate: f64, order: usize) -> Vec<(f64, f64)> {
    let e: Vec<f64> = x.windows(2).map(|w| w[1] - 0.97 * w[0]).collect();
    let cov = |i: usize, j: usize| (order..e.len()).map(|n| e[n - i] * e[n - j]).sum::<f64>();
    let a = solve((1..=order).map(|i| (1..=order).map(|j| cov(i, j)).chain([cov(i, 0)]).collect()).collect());
    // Roots of z^p - a1 z^(p-1) - ... by simultaneous iteration.
    let mut z: Vec<(f64, f64)> = (0..order).map(|k| (0.9 * (0.4 + 2.0 * k as f64).cos(), 0.9 * (0.4 + 2.0 * k as f64).sin())).collect();
    let mul = |p: (f64, f64), q: (f64, f64)| (p.0 * q.0 - p.1 * q.1, p.0 * q.1 + p.1 * q.0);
    for _ in 0..400 {
        for i in 0..order {
            let mut p = (1.0, 0.0);
            for c in &a {
                p = mul(p, z[i]);
                p.0 -= c;
            }
            let d = (0..order).filter(|j| *j != i).fold((1.0, 0.0), |d, j| mul(d, (z[i].0 - z[j].0, z[i].1 - z[j].1)));
            let n = d.0 * d.0 + d.1 * d.1 + 1e-300;
            let q = mul(p, (d.0 / n, -d.1 / n));
            z[i] = (z[i].0 - q.0, z[i].1 - q.1);
        }
    }
    let mut f: Vec<(f64, f64)> = z
        .iter()
        .filter(|z| z.1 > 0.0)
        .map(|z| (z.1.atan2(z.0) * rate / std::f64::consts::TAU, -z.0.hypot(z.1).ln() * rate / std::f64::consts::PI))
        .filter(|f| f.0 > 150.0 && f.1 < 500.0)
        .collect();
    f.sort_by(|a, b| a.0.total_cmp(&b.0));
    f
}

/// First two formants of a stretch of sound: the middle value over several short frames.
fn formants(x: &[f32]) -> (f64, f64) {
    let q = quarter(x);
    let (mut f1, mut f2) = (Vec::new(), Vec::new());
    for w in q.windows(360).step_by(120) {
        let r = resonances(w, 12_000.0, 14);
        if r.len() >= 2 {
            f1.push(r[0].0);
            f2.push(r[1].0);
        }
    }
    let mid = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    };
    (mid(&mut f1), mid(&mut f2))
}

#[test]
fn vowel_formants_are_near_their_targets() {
    let rate = 48_000.0;
    let mut wrong = Vec::new();
    for v in voices() {
        for (s, fin) in [("a", "a"), ("yi", "i"), ("wu", "u"), ("e", "e"), ("o", "o"), ("yu", "ü")] {
            // Harmonics sample the spectrum more closely in the low part of tone 3. At the top of a
            // high voice they are so far apart that the measurement finds them and not the formants.
            let x = say(&[(s, 3)], &v, rate);
            let (f1, f2) = formants(cut(&x, rate, 0.08, 0.24));
            let want = vowel_formants(fin).unwrap();
            let k = f64::from(v.formant_scale);
            let (w1, w2) = (f64::from(want[0]) * k, f64::from(want[1]) * k);
            println!("{} {s}: {f1:.0} {f2:.0}, target {w1:.0} {w2:.0}", v.id);
            if (f1 / w1 - 1.0).abs() > 0.15 || (f2 / w2 - 1.0).abs() > 0.15 {
                wrong.push(format!("{} {s}: {f1:.0} {f2:.0}, target {w1:.0} {w2:.0}", v.id));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn nasal_endings_differ() {
    let rate = 48_000.0;
    for v in voices() {
        for (n, ng) in [("ban", "bang"), ("ben", "beng"), ("bin", "bing"), ("wan", "wang"), ("zhen", "zheng")] {
            // Share of the energy of the murmur that lies between 1300 and 2300 Hz, in decibels.
            let mid = |s: &str| {
                let x = say(&[(s, 1)], &v, rate);
                let len = x.len() as f32 / rate;
                let p = power(cut(&x, rate, len - 0.10, len - 0.04), 512);
                let k = f64::from(v.formant_scale);
                let hz = |i: usize| i as f64 * 24_000.0 / 512.0 / k;
                let part: f64 = p.iter().enumerate().filter(|(i, _)| (1300.0..2300.0).contains(&hz(*i))).map(|p| p.1).sum();
                10.0 * (part / p.iter().sum::<f64>()).log10()
            };
            // Second formant late in the vowel, where the tongue is already moving.
            let late = |s: &str| {
                let x = say(&[(s, 4)], &v, rate);
                let len = x.len() as f32 / rate;
                formants(cut(&x, rate, len * 0.5, len * 0.5 + 0.06)).1
            };
            let (a, b) = (mid(n), mid(ng));
            println!("{} {n}/{ng}: murmur {a:.1} {b:.1} dB, F2 {:.0} {:.0}", v.id, late(n), late(ng));
            assert!((a - b).abs() > 3.0, "{} {n} {ng}: {a:.1} {b:.1}", v.id);
        }
    }
}

// ---------------------------------------------------------------- every syllable

fn check(x: &[f32], what: &str) {
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!((peak - 0.8).abs() < 0.01, "{what}: peak {peak}");
    assert!(x.iter().all(|v| v.is_finite()), "{what}");
    let dc = x.iter().sum::<f32>() / x.len() as f32;
    assert!(dc.abs() < 0.01, "{what}: offset {dc}");
    assert!(x[0].abs() < 0.001 && x[x.len() - 1].abs() < 0.001, "{what}: ends");
}

#[test]
fn every_syllable_is_spoken_cleanly() {
    let vs = voices();
    for (i, s) in SYLLABLES.split_whitespace().enumerate() {
        let v = &vs[i % 6];
        let t = (i / 6 % 4) as u8 + 1;
        let x = say(&[(s, t)], v, 24_000.0);
        check(&x, s);
        let len = x.len() as f32 / 24_000.0;
        assert!((0.15..0.9).contains(&len), "{s} {len}");
        assert!(matches!(hear(&x, 24_000.0), Heard::Voice(_)), "{s}{t} {}", v.id);
    }
}

#[test]
fn rates_and_odd_input_are_handled() {
    let v = voices()[0];
    for rate in [8_000.0, 16_000.0, 22_050.0, 44_100.0, 48_000.0, 96_000.0] {
        check(&say(&[("si", 1), ("chang", 2), ("r", 1), ("ni", 3)], &v, rate), &format!("{rate}"));
    }
    assert!(say(&[], &v, 48_000.0).is_empty());
    assert!(say(&[("字", 4)], &v, 48_000.0).is_empty());
    assert!(!known("字"));
    let odd = Voice { base_hz: 2000.0, range_semitones: 60.0, formant_scale: 9.0, breath: 7.0, speed: 0.0, ..v };
    check(&say(&[("ma", 4)], &odd, f32::NAN), "odd voice");
    let nan = Voice { base_hz: f32::NAN, range_semitones: f32::NAN, formant_scale: f32::NAN, breath: f32::NAN, speed: f32::NAN, ..v };
    check(&say(&[("ma", 4)], &nan, 24_000.0), "voice without numbers");
}

#[test]
fn neutral_syllable_is_shorter_and_lower_after_tone_one() {
    // 媽媽
    for v in voices() {
        let full = say(&[("ma", 1), ("ma", 1)], &v, 24_000.0);
        let x = say(&[("ma", 1), ("ma", 5)], &v, 24_000.0);
        assert!(full.len() as f32 > x.len() as f32 * 1.25, "{}", v.id);
        let Heard::Voice(c) = hear(&x, 24_000.0) else { panic!("{}", v.id) };
        let drop = c.pts[2][1] - c.pts[c.pts.len() - 3][1];
        // Level 5 to level 2 is three quarters of the range.
        assert!((drop / v.range_semitones - 0.75).abs() < 0.15, "{} {drop}", v.id);
    }
}

#[test]
fn the_same_input_gives_the_same_sound_and_voices_differ() {
    let vs = voices();
    let a = say(&[("ma", 1)], &vs[0], 24_000.0);
    assert_eq!(a, say(&[("ma", 1)], &vs[0], 24_000.0));
    // Two voices differ in at least one of pitch (2 semitones), size, breath or speed (10 percent).
    for (i, p) in vs.iter().enumerate() {
        for q in &vs[i + 1..] {
            let pitch = 12.0 * (p.base_hz / q.base_hz).log2().abs();
            assert!(pitch > 2.0, "{} {}", p.id, q.id);
            assert_ne!(p.formant_scale, q.formant_scale);
        }
    }
}
