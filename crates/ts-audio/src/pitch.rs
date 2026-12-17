//! Finds the pitch of a voice.
//!
//! The recording is low-pass filtered and reduced to about 12 kHz. Every frame is compared
//! with delayed copies of itself (the normalised square difference function). Each peak of
//! that function is a possible period. A best path through all frames then picks one
//! candidate per frame, or none. Jumps cost points on that path, which repairs frames where
//! the strongest peak is one octave off. A median filter removes single odd frames, and short
//! unclear stretches far from the rest of the voice are dropped.

use crate::dsp::{Biquad, rms};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// One analysis frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// Time of the middle of the frame, in seconds.
    pub t: f32,
    /// Pitch, or nothing when no voice was found.
    pub hz: Option<f32>,
    /// RMS level, 0 to 1.
    pub level: f32,
    /// How periodic the frame is, 0 to 1.
    pub clarity: f32,
}

/// Settings for [`track`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opts {
    pub min_hz: f32,
    pub max_hz: f32,
    /// Time from one frame to the next, in seconds.
    pub hop_s: f32,
    /// Length of one frame, in seconds.
    pub win_s: f32,
    /// Frames with an RMS level below this have no pitch.
    pub floor: f32,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { min_hz: 60.0, max_hz: 500.0, hop_s: 0.01, win_s: 0.05, floor: 0.004 }
    }
}

/// What [`hear`] found in a recording.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Heard {
    /// The recording is silent or nearly silent.
    TooQuiet,
    /// There is sound, but no voice with a pitch: noise, a whisper, a hum from the mains.
    NoVoice,
    Voice(Contour),
}

/// The pitch of a recording, ready to draw.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Contour {
    /// `x` runs from 0 to 1 over the voiced part. `y` is in semitones from the speaker's own median.
    pub pts: Vec<[f32; 2]>,
    /// Parts of the `x` axis without voice, as `[start, end]`. Do not draw a line across them.
    pub gaps: Vec<[f32; 2]>,
    /// Length of the voiced part, gaps included, in seconds.
    pub seconds: f32,
    /// The speaker's median pitch.
    pub median_hz: f32,
    /// Semitones between the lowest and highest pitch, leaving out the outer 5 percent on each side.
    pub range: f32,
}

/// Rate the analysis runs at. High enough for a good period estimate at 500 Hz, low enough to be quick.
const WORK_RATE: f32 = 12_000.0;

/// Low-pass filters and keeps every `n`th sample, so that higher sounds do not fold down.
fn decimate(x: &[f32], n: usize) -> Vec<f32> {
    let clean = |v: f32| if v.is_finite() { v } else { 0.0 };
    if n <= 1 {
        return x.iter().map(|v| clean(*v)).collect();
    }
    let half = 8 * n as isize;
    let cut = 0.42 / n as f32;
    let mut taps: Vec<f32> = (-half..=half)
        .map(|i| {
            let i = i as f32;
            let sinc = if i == 0.0 { 2.0 * cut } else { (2.0 * PI * cut * i).sin() / (PI * i) };
            sinc * (0.5 + 0.5 * (PI * i / (half as f32 + 1.0)).cos())
        })
        .collect();
    let sum: f32 = taps.iter().sum();
    taps.iter_mut().for_each(|t| *t /= sum);
    (0..x.len().div_ceil(n))
        .map(|k| {
            let first = (k * n) as isize - half;
            let from = first.max(0) as usize;
            let skip = (from as isize - first) as usize;
            x[from.min(x.len())..].iter().zip(&taps[skip..]).map(|(v, t)| clean(*v) * t).sum()
        })
        .collect()
}

/// Sum of products, in eight lanes so that the compiler can use vector instructions.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0.0f32; 8];
    let ((ac, at), (bc, bt)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let tail: f32 = at.iter().zip(bt).map(|(x, y)| x * y).sum();
    for (p, q) in ac.iter().zip(bc) {
        for i in 0..8 {
            acc[i] += p[i] * q[i];
        }
    }
    acc.iter().sum::<f32>() + tail
}

/// Shortest stretch compared with its delayed copy.
const LEAST_COMPARED_S: f32 = 0.018;
/// The analysis uses sound below this. Higher harmonics stop matching from one period to the
/// next when the pitch moves fast, and they carry most of the breath noise.
const TOP_HZ: f32 = 1000.0;

/// Possible periods of one frame, as (hertz, clarity).
fn candidates(w: &[f32], lo: usize, hi: usize, rate: f32, nsdf: &mut Vec<f32>) -> Vec<(f32, f32)> {
    let n = w.len();
    let hi = hi.min(n * 3 / 4);
    let mut energy = vec![0.0f32; n + 1];
    for (i, v) in w.iter().enumerate() {
        energy[i + 1] = energy[i] + v * v;
    }
    nsdf.clear();
    if energy[n] < 1e-9 || hi < lo + 2 {
        return Vec::new();
    }
    let least = LEAST_COMPARED_S * rate;
    nsdf.extend((lo..=hi).map(|lag| {
        // Two neighbouring stretches of sound, `len` samples each, around the middle of the frame.
        // A short period needs only a short stretch. The whole frame would blur a fast fall.
        let len = ((lag as f32 * 1.5).max(least) as usize).min(n - lag);
        let a = (n - lag - len) / 2;
        let b = a + lag;
        let m = energy[a + len] - energy[a] + energy[b + len] - energy[b];
        if m > 1e-9 { 2.0 * dot(&w[a..a + len], &w[b..b + len]) / m } else { 0.0 }
    }));
    let mut out = Vec::new();
    for (i, p) in nsdf.windows(3).enumerate() {
        let (a, b, c) = (p[0], p[1], p[2]);
        if b > 0.3 && b >= a && b > c {
            // A parabola through the three points gives the period between samples.
            let d = a - 2.0 * b + c;
            let off = if d.abs() > 1e-9 { (0.5 * (a - c) / d).clamp(-0.5, 0.5) } else { 0.0 };
            let top = b - 0.25 * (a - c) * off;
            out.push((rate / ((lo + i + 1) as f32 + off), top.min(1.0)));
        }
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out.truncate(6);
    out
}

/// Clarity a frame needs before it counts as voiced.
const VOICING: f32 = 0.5;
/// Small preference for the higher of two equal candidates: two periods match as well as one.
const OCTAVE_COST: f32 = 0.03;
/// Cost of a jump of one octave between neighbouring frames.
const JUMP_COST: f32 = 0.5;
/// Cost of going from voiced to unvoiced or back.
const SWITCH_COST: f32 = 0.14;

/// Best path through the candidates. Returns the index chosen in each frame.
fn best_path(c: &[Vec<(f32, f32)>], o: &Opts) -> Vec<Option<usize>> {
    let step = (0.01 / o.hop_s).clamp(0.2, 5.0);
    // State 0 is "no voice"; state k + 1 is candidate k.
    let own = |f: usize, s: usize| {
        if s == 0 { VOICING } else { c[f][s - 1].1 - OCTAVE_COST * (o.max_hz / c[f][s - 1].0).log2() }
    };
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(c.len());
    let mut score: Vec<f32> = Vec::new();
    for f in 0..c.len() {
        let mut next = Vec::with_capacity(c[f].len() + 1);
        let mut from = Vec::with_capacity(c[f].len() + 1);
        for s in 0..=c[f].len() {
            let mut best = (0, if score.is_empty() { 0.0 } else { f32::MIN });
            for (p, sc) in score.iter().enumerate() {
                let cost = match (p, s) {
                    (0, 0) => 0.0,
                    (0, _) | (_, 0) => SWITCH_COST * step,
                    _ => JUMP_COST * step * (c[f][s - 1].0 / c[f - 1][p - 1].0).log2().abs(),
                };
                if sc - cost > best.1 {
                    best = (p, sc - cost);
                }
            }
            next.push(best.1 + own(f, s));
            from.push(best.0);
        }
        score = next;
        back.push(from);
    }
    let mut s = (0..score.len()).max_by(|a, b| score[*a].total_cmp(&score[*b])).unwrap_or(0);
    let mut out = vec![None; c.len()];
    for f in (0..c.len()).rev() {
        out[f] = s.checked_sub(1);
        s = back[f][s];
    }
    out
}

/// Replaces each voiced value by the median of up to five neighbours in the same voiced run.
fn smooth(v: &mut [Option<f32>]) {
    let old = v.to_vec();
    for i in 0..v.len() {
        if old[i].is_none() {
            continue;
        }
        // The window shrinks evenly at the ends of a run, so a rising or falling end is not flattened.
        let mut r = 0;
        while r < 2 && i > r && old[i - r - 1].is_some() && old.get(i + r + 1).is_some_and(|x| x.is_some()) {
            r += 1;
        }
        let mut near: Vec<f32> = old[i - r..=i + r].iter().flatten().copied().collect();
        near.sort_by(f32::total_cmp);
        v[i] = Some(near[r]);
    }
}

/// A change of more than this many semitones from one frame to the next is not made by a voice.
/// The fastest fourth tone moves about one semitone in 10 ms.
const BREAK: f32 = 4.0;

/// Removes short stretches of pitch that do not belong to the voice. Breath after p, t, k, q, ch
/// and c, and the dying end of a vowel before a closure, can look periodic for a few frames,
/// often an octave or more away. One such stretch would spoil the height and range of the word.
fn drop_strays(v: &mut [Option<f32>], clarity: impl Fn(usize) -> f32, hop_s: f32) {
    let semis = |hz: f32| 12.0 * hz.log2();
    // Stretches without a break: (first frame, frame after the last).
    let mut parts: Vec<(usize, usize)> = Vec::new();
    for i in 0..v.len() {
        let Some(hz) = v[i] else { continue };
        let joined = i > 0 && v[i - 1].is_some_and(|b| (semis(hz) - semis(b)).abs() <= BREAK);
        match parts.last_mut() {
            Some(p) if joined => p.1 = i + 1,
            _ => parts.push((i, i + 1)),
        }
    }
    let seconds = |p: &(usize, usize)| (p.1 - p.0) as f32 * hop_s;
    let (sure, unsure): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| {
        let best = (p.0..p.1).map(&clarity).fold(0.0, f32::max);
        seconds(p) >= 0.12 || (seconds(p) >= MIN_RUN_S && best >= 0.9)
    });
    let (low, high) = sure
        .iter()
        .flat_map(|p| v[p.0..p.1].iter().flatten())
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), hz| (a.min(semis(*hz)), b.max(semis(*hz))));
    if sure.is_empty() {
        return;
    }
    // Read before anything is removed: a stretch that touches another one was split from it by a break.
    let voiced: Vec<bool> = v.iter().map(Option::is_some).collect();
    for p in unsure {
        let touches = (p.0 > 0 && voiced[p.0 - 1]) || voiced.get(p.1).is_some_and(|x| *x);
        let outside = v[p.0..p.1].iter().flatten().any(|hz| !(low - 3.0..=high + 3.0).contains(&semis(*hz)));
        if outside || touches || seconds(&p) < MIN_RUN_S {
            v[p.0..p.1].fill(None);
        }
    }
}

/// Pitch, level and clarity of every frame. Settings that make no sense are replaced by
/// near ones that do. Empty audio or a rate below 2000 Hz gives no frames.
pub fn track(samples: &[f32], rate: f32, o: &Opts) -> Vec<Frame> {
    if samples.is_empty() || !rate.is_finite() || rate < 2000.0 {
        return Vec::new();
    }
    let d = Opts::default();
    let pick = |v: f32, def: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { def };
    let min_hz = pick(o.min_hz, d.min_hz, 40.0, 800.0);
    let o = Opts {
        min_hz,
        max_hz: pick(o.max_hz, d.max_hz, min_hz * 1.5, 1600.0),
        hop_s: pick(o.hop_s, d.hop_s, 0.002, 0.1),
        win_s: pick(o.win_s, d.win_s, 2.2 / min_hz, 0.2),
        floor: pick(o.floor, d.floor, 0.0, 1.0),
    };

    let n = ((rate / WORK_RATE).round() as usize).max(1);
    let low = rate / n as f32;
    let mut x = decimate(samples, n);
    // Rumble below the voice range has slow swings that look periodic.
    let mut hp = Biquad::high(o.min_hz * 0.8, low);
    let mut lp = Biquad::low((TOP_HZ).max(o.max_hz * 2.0).min(low * 0.4), low);
    x.iter_mut().for_each(|v| *v = lp.run(hp.run(*v)));

    let mean = samples.iter().filter(|v| v.is_finite()).sum::<f32>() / samples.len() as f32;
    let seconds = samples.len() as f32 / rate;
    let count = (seconds / o.hop_s).floor() as usize + 1;
    let half = o.win_s / 2.0;
    let cut = |t: f32, r: f32, len: usize| (((t - half) * r).max(0.0) as usize).min(len)..(((t + half) * r) as usize).min(len);
    let (lo, hi) = ((low / o.max_hz).floor() as usize, (low / o.min_hz).ceil() as usize);
    let lo = lo.saturating_sub(1).max(2);

    let mut nsdf = Vec::new();
    let mut frames = Vec::with_capacity(count);
    let mut cands = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 * o.hop_s;
        let win = &samples[cut(t, rate, samples.len())];
        let level = (win.iter().filter(|v| v.is_finite()).map(|v| (v - mean) * (v - mean)).sum::<f32>() / win.len().max(1) as f32).sqrt();
        let mut c = if level >= o.floor.max(1e-6) { candidates(&x[cut(t, low, x.len())], lo, hi + 1, low, &mut nsdf) } else { Vec::new() };
        c.retain(|c| c.0 >= o.min_hz && c.0 <= o.max_hz);
        frames.push(Frame { t, hz: None, level: level.min(1.0), clarity: c.first().map_or(0.0, |c| c.1) });
        cands.push(c);
    }
    let path = best_path(&cands, &o);
    let mut hz: Vec<Option<f32>> = path.iter().zip(&cands).map(|(p, c)| p.map(|k| c[k].0)).collect();
    smooth(&mut hz);
    let chosen = |i: usize| path[i].map_or(0.0, |k: usize| cands[i][k].1);
    drop_strays(&mut hz, chosen, o.hop_s);
    for (i, f) in frames.iter_mut().enumerate() {
        f.hz = hz[i];
        if path[i].is_some() {
            f.clarity = chosen(i);
        }
    }
    frames
}

/// Value at a share `q` (0 to 1) of a sorted list.
fn quantile(sorted: &[f32], q: f32) -> f32 {
    match sorted.len() {
        0 => 0.0,
        n => sorted[((n - 1) as f32 * q).round() as usize],
    }
}

fn sorted(v: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut v: Vec<f32> = v.collect();
    v.sort_by(f32::total_cmp);
    v
}

/// Level (RMS of the loudest frames) below which a recording counts as silent.
const QUIET: f32 = 0.006;
/// Shorter voiced runs are dropped: they are clicks or chance matches in noise.
const MIN_RUN_S: f32 = 0.04;
/// Less voice than this in total is not enough for a curve.
const MIN_VOICE_S: f32 = 0.08;
/// A pause longer than this separates the word from other sounds in the recording.
const MAX_PAUSE_S: f32 = 0.4;

/// Finds the voice in a recording and returns its pitch curve.
pub fn hear(samples: &[f32], rate: f32) -> Heard {
    // The gate below follows the level of the recording. The fixed floor is set low, because in a
    // recording from a quiet microphone it would remove the weak vowels i, u and ü.
    let o = Opts { floor: 0.001, ..Opts::default() };
    let mut frames = track(samples, rate, &o);
    let levels = sorted(frames.iter().map(|f| f.level));
    let loud = quantile(&levels, 0.95);
    if frames.is_empty() || loud < QUIET {
        return Heard::TooQuiet;
    }
    // Frames near the background level belong to the room and not to the speaker. The second
    // limit keeps the gate below the quiet parts of a voice that fills the whole recording.
    let back = quantile(&levels, 0.1);
    let gate = (back * 1.6).min(loud * 0.15).max(loud * 0.05);
    frames.iter_mut().for_each(|f| {
        if f.level < gate {
            f.hz = None;
        }
    });

    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        match runs.last_mut() {
            Some(r) if f.hz.is_some() && r.1 == i => r.1 = i + 1,
            _ if f.hz.is_some() => runs.push((i, i + 1)),
            _ => {}
        }
    }
    // Where a vowel stops, the window holds only its last moment, and the pitch of the first and
    // last frames can bend away. Up to three such frames are cut from each end.
    let bent = |edge: usize, inner: usize| {
        let (e, i) = (&frames[edge], &frames[inner]);
        let off = match (e.hz, i.hz) {
            (Some(a), Some(b)) => 12.0 * (a / b).log2().abs(),
            _ => 0.0,
        };
        e.clarity < 0.9 && i.clarity >= 0.95 && off > 0.8
    };
    for r in &mut runs {
        for _ in 0..3 {
            if r.1 - r.0 > 8 && bent(r.0, r.0 + 3) {
                r.0 += 1;
            }
            if r.1 - r.0 > 8 && bent(r.1 - 1, r.1 - 4) {
                r.1 -= 1;
            }
        }
    }
    runs.retain(|r| (r.1 - r.0) as f32 * o.hop_s >= MIN_RUN_S);
    let Some(main) = (0..runs.len()).max_by_key(|i| runs[*i].1 - runs[*i].0) else {
        return Heard::NoVoice;
    };
    let near = |a: (usize, usize), b: (usize, usize)| (b.0 - a.1) as f32 * o.hop_s <= MAX_PAUSE_S;
    let (mut a, mut b) = (main, main);
    while a > 0 && near(runs[a - 1], runs[a]) {
        a -= 1;
    }
    while b + 1 < runs.len() && near(runs[b], runs[b + 1]) {
        b += 1;
    }
    let runs = &runs[a..=b];
    let voiced: Vec<usize> = runs.iter().flat_map(|r| r.0..r.1).collect();
    if voiced.len() as f32 * o.hop_s < MIN_VOICE_S {
        return Heard::NoVoice;
    }
    let clear = voiced.iter().map(|i| frames[*i].clarity).sum::<f32>() / voiced.len() as f32;
    // Noise from a fan or a pipe has a blurred pitch and one level from start to end. Speech is
    // clearer, and its level changes, so a recording with one level has to be clearer still.
    let even = quantile(&levels, 0.9) < 2.0 * back;
    if clear < if even { 0.8 } else { 0.7 } {
        return Heard::NoVoice;
    }

    let semis = |hz: f32| 12.0 * hz.log2();
    let pitch = sorted(voiced.iter().filter_map(|i| frames[*i].hz).map(semis));
    let median = quantile(&pitch, 0.5);
    // A voice always wavers. A tone at one pitch in a recording that stays at one level from
    // start to end is electrical hum or a machine.
    let steady = quantile(&levels, 0.9) < 1.2 * back;
    let still = quantile(&pitch, 0.9) - quantile(&pitch, 0.1) < 0.1;
    if steady && still {
        return Heard::NoVoice;
    }

    let (first, last) = (runs[0].0, runs[runs.len() - 1].1 - 1);
    let span = (last - first).max(1) as f32;
    let x = |i: usize| (i - first) as f32 / span;
    Heard::Voice(Contour {
        pts: voiced.iter().filter_map(|i| frames[*i].hz.map(|h| [x(*i), semis(h) - median])).collect(),
        gaps: runs.windows(2).map(|w| [x(w[0].1 - 1), x(w[1].0)]).collect(),
        seconds: span * o.hop_s,
        median_hz: (median / 12.0).exp2(),
        range: quantile(&pitch, 0.95) - quantile(&pitch, 0.05),
    })
}

/// RMS level of a block of samples, for a level meter while recording.
pub fn level(samples: &[f32]) -> f32 {
    let r = rms(samples);
    if r.is_finite() { r.min(1.0) } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::Rng;

    /// A buzz with twelve harmonics whose pitch follows `hz(t)`.
    fn buzz(rate: f32, seconds: f32, amp: f32, hz: impl Fn(f32) -> f32) -> Vec<f32> {
        let mut ph = 0.0f32;
        (0..(seconds * rate) as usize)
            .map(|i| {
                ph = (ph + hz(i as f32 / rate) / rate).fract();
                amp * (1..=12).map(|k| (2.0 * PI * ph * k as f32).sin() / k as f32).sum::<f32>()
            })
            .collect()
    }
    fn noise(n: usize, amp: f32, seed: u32) -> Vec<f32> {
        let mut r = Rng::new(seed);
        (0..n).map(|_| amp * r.uni()).collect()
    }
    fn pad(v: &[f32], n: usize) -> Vec<f32> {
        let mut o = vec![0.0; n];
        o.extend(v);
        o.extend(vec![0.0; n]);
        o
    }

    #[test]
    fn steady_pitches_are_exact_at_common_rates() {
        for rate in [8_000.0, 16_000.0, 22_050.0, 44_100.0, 48_000.0, 96_000.0] {
            for want in [75.0, 110.0, 196.0, 262.0, 440.0] {
                let f = track(&buzz(rate, 0.3, 0.2, |_| want), rate, &Opts::default());
                let mid = &f[4..f.len() - 4];
                for f in mid {
                    let got = f.hz.unwrap_or(0.0);
                    assert!((got / want - 1.0).abs() < 0.01, "{rate} {want} {got}");
                }
            }
        }
    }

    #[test]
    fn a_glide_has_no_octave_jumps() {
        let hz = |t: f32| 300.0 * (-t / 0.4f32).exp2();
        let f = track(&buzz(48_000.0, 0.5, 0.2, hz), 48_000.0, &Opts::default());
        for f in &f[4..f.len() - 4] {
            let e = 12.0 * (f.hz.unwrap_or(1.0) / hz(f.t)).log2();
            assert!(e.abs() < 0.4, "{} {e}", f.t);
        }
    }

    #[test]
    fn repairs_frames_with_a_strong_octave_error() {
        // Every second pulse is weaker in the middle of the sound, so two periods match
        // better than one there.
        let rate = 16_000.0;
        let mut v = vec![0.0f32; 8000];
        for k in 0..100 {
            let amp = if (40..46).contains(&k) && k % 2 == 1 { 0.45 } else { 0.8 };
            for j in 0..40 {
                v[k * 80 + j] += amp * (-(j as f32) / 8.0).exp() * (j as f32 * 0.9).cos();
            }
        }
        let f = track(&v, rate, &Opts::default());
        for f in &f[4..f.len() - 5] {
            assert!((f.hz.unwrap_or(0.0) - 200.0).abs() < 6.0, "{f:?}");
        }
    }

    #[test]
    fn short_unclear_stretches_far_from_the_voice_are_dropped() {
        let voice = |n: usize| vec![Some(200.0); n];
        let mut v = voice(20);
        v.extend([Some(410.0); 5]); // touches the voice
        v.extend([None; 10]);
        v.extend([Some(205.0); 5]); // unclear, but at the height of the voice
        v.extend([None; 5]);
        v.extend([Some(420.0); 5]); // unclear and an octave away
        v.extend([None; 5]);
        v.extend([Some(120.0); 5]); // low but clear: a neutral syllable
        let clarity = |i: usize| if !(20..55).contains(&i) { 0.98 } else { 0.8 };
        let mut got = v.clone();
        drop_strays(&mut got, clarity, 0.01);
        let mut want = v;
        want[20..25].fill(None);
        want[45..50].fill(None);
        assert_eq!(got, want);
        // With nothing sure to compare with, nothing is dropped.
        let mut few = vec![Some(200.0); 5];
        drop_strays(&mut few, |_| 0.6, 0.01);
        assert_eq!(few, vec![Some(200.0); 5]);
    }

    #[test]
    fn silence_is_too_quiet() {
        assert_eq!(hear(&[], 48_000.0), Heard::TooQuiet);
        assert_eq!(hear(&[0.0; 48_000], 48_000.0), Heard::TooQuiet);
        assert_eq!(hear(&noise(48_000, 0.002, 5), 48_000.0), Heard::TooQuiet);
        // A constant offset is not a sound.
        assert_eq!(hear(&[0.3; 48_000], 48_000.0), Heard::TooQuiet);
    }

    #[test]
    fn noise_never_gives_a_curve() {
        for seed in 1..9 {
            for amp in [0.02, 0.6] {
                let white = noise(96_000, amp, seed);
                assert_eq!(hear(&white, 48_000.0), Heard::NoVoice, "white {seed} {amp}");
                // Two low-pass filters: pink-like and brown-like room noise.
                for a in [0.9f32, 0.995] {
                    let mut y = 0.0;
                    let mut soft: Vec<f32> = white
                        .iter()
                        .map(|x| {
                            y = a * y + (1.0 - a) * x;
                            y
                        })
                        .collect();
                    crate::dsp::set_peak(&mut soft, amp);
                    let h = hear(&soft, 48_000.0);
                    assert!(matches!(h, Heard::NoVoice | Heard::TooQuiet), "low {seed} {amp} {a} {h:?}");
                }
            }
        }
    }

    #[test]
    fn a_fan_with_a_blurred_note_is_not_a_voice() {
        for (hz, q) in [(120.0, 3.0), (200.0, 2.0), (200.0, 4.0), (400.0, 5.0)] {
            for seed in 1..6 {
                let mut f = Biquad::band(hz, q, 16_000.0);
                let mut v: Vec<f32> = noise(32_000, 1.0, seed).iter().map(|x| f.run(*x)).collect();
                crate::dsp::set_peak(&mut v, 0.3);
                assert_eq!(hear(&v, 16_000.0), Heard::NoVoice, "{hz} {q} {seed}");
            }
        }
    }

    #[test]
    fn mains_hum_is_not_a_voice() {
        for hz in [60.0, 100.0, 120.0] {
            let mut v = buzz(48_000.0, 2.0, 0.05, |_| hz);
            v.iter_mut().zip(noise(96_000, 0.005, 3)).for_each(|(a, b)| *a += b);
            assert_eq!(hear(&v, 48_000.0), Heard::NoVoice, "{hz}");
        }
    }

    #[test]
    fn hears_a_voice_over_room_noise() {
        let mut v = pad(&buzz(48_000.0, 0.4, 0.1, |t| 150.0 * (t / 0.4 * 0.5).exp2()), 24_000);
        v.iter_mut().zip(noise(80_000, 0.02, 3)).for_each(|(a, b)| *a += b);
        let Heard::Voice(c) = hear(&v, 48_000.0) else { panic!("no voice") };
        assert!((c.seconds - 0.4).abs() < 0.07, "{}", c.seconds);
        assert!((c.range - 5.5).abs() < 1.0, "{}", c.range);
        assert!((c.median_hz - 178.0).abs() < 6.0, "{}", c.median_hz);
        assert!(c.pts.first().unwrap()[1] < -2.0 && c.pts.last().unwrap()[1] > 2.0);
        assert!(c.gaps.is_empty());
        assert_eq!((c.pts[0][0], c.pts[c.pts.len() - 1][0]), (0.0, 1.0));
    }

    #[test]
    fn a_pause_becomes_a_gap_and_a_far_sound_is_left_out() {
        let one = buzz(16_000.0, 0.2, 0.2, |_| 200.0);
        let mut v = pad(&one, 1600);
        v.extend(pad(&buzz(16_000.0, 0.2, 0.2, |_| 150.0), 0));
        v.extend(vec![0.0; 16_000]);
        v.extend(buzz(16_000.0, 0.1, 0.2, |_| 400.0));
        let Heard::Voice(c) = hear(&v, 16_000.0) else { panic!("no voice") };
        assert_eq!(c.gaps.len(), 1);
        assert!(c.seconds < 0.6);
        assert!(c.gaps[0][0] > 0.3 && c.gaps[0][1] < 0.7, "{:?}", c.gaps);
    }

    #[test]
    fn strange_input_does_not_panic() {
        let o = Opts { min_hz: f32::NAN, max_hz: 0.0, hop_s: 0.0, win_s: -1.0, floor: f32::INFINITY };
        track(&[0.1; 3000], 48_000.0, &o);
        assert!(track(&[0.1; 10], f32::NAN, &Opts::default()).is_empty());
        assert!(track(&[0.1; 10], 0.0, &Opts::default()).is_empty());
        let mut v = buzz(48_000.0, 0.3, 0.2, |t| 200.0 + 100.0 * t);
        v[5000] = f32::NAN;
        v[5001] = f32::INFINITY;
        assert!(matches!(hear(&v, 48_000.0), Heard::Voice(_)));
        hear(&[0.5], 48_000.0);
    }
}
