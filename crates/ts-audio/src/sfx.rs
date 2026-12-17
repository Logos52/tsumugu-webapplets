//! Short game sounds made from code. All are quiet (peak 0.35 or less) so that they stay
//! behind speech, and all start and end in silence.

use crate::dsp::{Biquad, Rng, fade, safe_rate, set_peak};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

/// A game sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sfx {
    /// A button.
    Tap,
    /// A tile is picked up.
    Pick,
    /// A tile is put down.
    Drop,
    /// A correct answer.
    Right,
    /// A wrong answer: two low, soft notes.
    Wrong,
    /// A correct answer inside a streak. The pitch rises with the length of the streak, up to 12.
    Combo(u8),
    /// A level is done.
    Level,
    /// A game is done.
    Finish,
    /// A clock tick.
    Tick,
    /// A card or panel moves.
    Whoosh,
}

/// One struck note with a soft start: a fundamental and a few quieter partials.
struct Note {
    start: f32,
    /// Pitch at the start and at the end.
    hz: (f32, f32),
    len: f32,
    gain: f32,
    /// Level of each partial above the first, as (ratio, gain).
    partials: &'static [(f32, f32)],
}

const BELL: &[(f32, f32)] = &[(2.0, 0.28), (3.0, 0.10), (4.2, 0.04)];
const WOOD: &[(f32, f32)] = &[(2.7, 0.22)];
const SOFT: &[(f32, f32)] = &[(2.0, 0.08)];

fn play(notes: &[Note], rate: f32) -> Vec<f32> {
    let end = notes.iter().map(|n| n.start + n.len).fold(0.0, f32::max);
    let mut out = vec![0.0f32; (end * rate) as usize];
    for n in notes {
        let count = (n.len * rate) as usize;
        let from = (n.start * rate) as usize;
        let mut phase = 0.0f32;
        for (i, o) in out.iter_mut().skip(from).take(count).enumerate() {
            let x = i as f32 / count as f32;
            phase += (n.hz.0 + (n.hz.1 - n.hz.0) * x) / rate;
            let rise = (i as f32 / (0.005 * rate)).min(1.0);
            let body = (TAU * phase).sin() * (-4.5 * x).exp();
            // Higher partials die away sooner, as in a struck bar.
            let top: f32 = n.partials.iter().map(|(r, g)| g * (TAU * phase * r).sin() * (-4.5 * x * r).exp()).sum();
            *o += n.gain * rise * (1.0 - x) * (body + top);
        }
    }
    out
}

/// Frequency of a step of the major pentatonic scale above C5. Any two steps sound well together.
fn scale(step: u8) -> f32 {
    const STEPS: [f32; 5] = [0.0, 2.0, 4.0, 7.0, 9.0];
    let s = STEPS[usize::from(step % 5)] + 12.0 * f32::from(step / 5);
    523.25 * (s / 12.0).exp2()
}

/// Makes the samples of one sound, mono at `rate`. A rate outside 8000 to 192000 Hz is moved to
/// the nearest limit.
pub fn render(s: Sfx, rate: f32) -> Vec<f32> {
    let rate = safe_rate(rate);
    let note = |start, hz, len, gain, partials| Note { start, hz: (hz, hz), len, gain, partials };
    let bend = |from, to, len, partials| Note { start: 0.0, hz: (from, to), len, gain: 1.0, partials };
    let (mut v, peak) = match s {
        Sfx::Tap => (play(&[bend(520.0, 430.0, 0.06, WOOD)], rate), 0.22),
        Sfx::Pick => (play(&[bend(440.0, 620.0, 0.09, SOFT)], rate), 0.24),
        Sfx::Drop => (play(&[bend(330.0, 190.0, 0.12, WOOD)], rate), 0.28),
        Sfx::Right => (play(&[note(0.0, scale(2), 0.22, 0.8, BELL), note(0.08, scale(5), 0.30, 1.0, BELL)], rate), 0.30),
        // Low, nearly pure notes a whole tone apart. No buzz and no clash between them.
        Sfx::Wrong => (play(&[note(0.0, 247.0, 0.18, 1.0, SOFT), note(0.12, 220.0, 0.24, 0.9, SOFT)], rate), 0.20),
        Sfx::Combo(n) => {
            // One octave below the other sounds, so that the longest streak is not shrill.
            let k = n.clamp(1, 12) - 1;
            (play(&[note(0.0, scale(k) / 2.0, 0.16, 0.7, BELL), note(0.06, scale(k + 2) / 2.0, 0.28, 1.0, BELL)], rate), 0.30)
        }
        Sfx::Level => {
            let n: Vec<Note> = [0, 2, 3, 5].iter().enumerate().map(|(i, k)| note(i as f32 * 0.1, scale(*k), 0.5, 0.9, BELL)).collect();
            (play(&n, rate), 0.32)
        }
        Sfx::Finish => {
            let mut n: Vec<Note> = [0, 2, 3].iter().enumerate().map(|(i, k)| note(i as f32 * 0.12, scale(*k), 0.4, 0.8, BELL)).collect();
            // A chord at the end.
            n.extend([0, 2, 3, 5].iter().map(|k| note(0.38, scale(*k), 0.76, 0.55, BELL)));
            (play(&n, rate), 0.34)
        }
        Sfx::Tick => (play(&[note(0.0, 1400.0, 0.03, 1.0, WOOD)], rate), 0.14),
        Sfx::Whoosh => (whoosh(rate), 0.18),
    };
    fade(&mut v, (0.003 * rate) as usize);
    set_peak(&mut v, peak);
    v
}

/// Noise through a band that moves up and then down.
fn whoosh(rate: f32) -> Vec<f32> {
    let n = (0.26 * rate) as usize;
    let mut rng = Rng::new(7);
    let mut out = vec![0.0f32; n];
    // Fixed bands that fade in and out one after another: a moving filter without clicks.
    const BANDS: [f32; 7] = [500.0, 750.0, 1100.0, 1600.0, 1100.0, 750.0, 500.0];
    for (k, hz) in BANDS.iter().enumerate() {
        let centre = (k as f32 + 0.5) / BANDS.len() as f32;
        let mut f = Biquad::band(*hz, 1.2, rate);
        for (i, o) in out.iter_mut().enumerate() {
            let d = (i as f32 / n as f32 - centre).abs() * BANDS.len() as f32 / 1.5;
            let y = f.run(rng.uni());
            if d < 1.0 {
                *o += y * (0.5 + 0.5 * (PI * d).cos());
            }
        }
    }
    let all = |i: usize| (PI * i as f32 / n as f32).sin();
    out.iter_mut().enumerate().for_each(|(i, o)| *o *= all(i));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::rms;

    fn all() -> Vec<Sfx> {
        use Sfx::*;
        let mut v = vec![Tap, Pick, Drop, Right, Wrong, Level, Finish, Tick, Whoosh];
        v.extend((0..=20).chain([255]).map(Combo));
        v
    }

    /// Share of the energy above `hz`, from a high-pass filter.
    fn above(v: &[f32], hz: f32, rate: f32) -> f32 {
        let mut f = Biquad::high(hz, rate);
        let h: Vec<f32> = v.iter().map(|x| f.run(*x)).collect();
        (rms(&h) / rms(v)).powi(2)
    }

    #[test]
    fn sounds_are_quiet_short_and_start_and_end_in_silence() {
        for rate in [22_050.0, 48_000.0] {
            for s in all() {
                let v = render(s, rate);
                let peak = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                assert!(peak > 0.1 && peak <= 0.35, "{s:?} {peak}");
                let most = if matches!(s, Sfx::Finish | Sfx::Level) { 1.2 } else { 0.4 };
                assert!(v.len() as f32 / rate < most, "{s:?} {}", v.len() as f32 / rate);
                assert!(v[0].abs() < 0.001 && v[v.len() - 1].abs() < 0.001, "{s:?}");
                assert!(v.iter().all(|x| x.is_finite()));
                let dc = v.iter().sum::<f32>() / v.len() as f32;
                assert!(dc.abs() < 0.01, "{s:?} {dc}");
            }
        }
    }

    #[test]
    fn a_longer_streak_is_higher() {
        // Zero crossings of the whole sound follow its pitch.
        let pitch = |n| {
            let v = render(Sfx::Combo(n), 48_000.0);
            v.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
        };
        for n in 1..12 {
            assert!(pitch(n + 1) > pitch(n), "{n}");
        }
        assert_eq!(render(Sfx::Combo(12), 48_000.0), render(Sfx::Combo(200), 48_000.0));
    }

    #[test]
    fn wrong_is_softer_than_right() {
        let (w, r) = (render(Sfx::Wrong, 48_000.0), render(Sfx::Right, 48_000.0));
        assert!(rms(&w) < rms(&r));
        // The ear is most sensitive above about 2000 Hz. Almost nothing lies above even 1000 Hz.
        assert!(above(&w, 1000.0, 48_000.0) < 0.01);
    }
}
