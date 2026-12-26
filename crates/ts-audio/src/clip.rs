use crate::dsp::fade;
use std::f32::consts::PI;
use std::ops::Range;

pub const LEAD_MS: f64 = 12.0;
const TAIL_MS: f32 = 60.0;
const BLOCK_MS: f32 = 4.0;

pub fn heard(v: &[f32], rate: f32) -> Range<usize> {
    let block = ((BLOCK_MS / 1000.0 * rate) as usize).max(1);
    let loud: Vec<f32> = v.chunks(block).map(|b| b.iter().fold(0.0f32, |m, x| m.max(x.abs()))).collect();
    let top = loud.iter().copied().fold(0.0, f32::max);
    if top < 1e-4 {
        return 0..v.len();
    }
    let mut sorted = loud.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted[sorted.len() / 20];
    let line = (top * 0.006).max(floor * 3.0).min(top * 0.05);
    let first = loud.iter().position(|x| *x >= line).unwrap_or(0) * block;
    let last = (loud.iter().rposition(|x| *x >= line).unwrap_or(loud.len()) + 1) * block;
    let lead = (LEAD_MS as f32 / 1000.0 * rate) as usize;
    let tail = (TAIL_MS / 1000.0 * rate) as usize;
    first.saturating_sub(lead)..(last + tail).min(v.len())
}

pub fn cut(v: &[f32], rate: f32) -> Vec<f32> {
    let mut out = v[heard(v, rate)].to_vec();
    fade(&mut out, (0.003 * rate) as usize);
    out
}

pub fn slower(v: &[f32], speed: f32, rate: f32) -> Vec<f32> {
    let hop = ((0.020 * rate) as usize).max(8);
    let reach = (0.012 * rate) as usize;
    let size = 2 * hop;
    let skip = ((rate / 6000.0) as usize).max(1);
    if v.len() < size + 2 * reach || !(0.2..5.0).contains(&speed) || (speed - 1.0).abs() < 0.01 {
        return v.to_vec();
    }
    let window: Vec<f32> = (0..size).map(|i| 0.5 - 0.5 * (PI * i as f32 / hop as f32).cos()).collect();
    let long = (v.len() as f32 / speed) as usize;
    let mut out = vec![0.0f32; long + size];
    let last = v.len() - size;
    let mut from = 0usize;
    let mut at = 0usize;
    while at < long {
        for (i, w) in window.iter().enumerate() {
            let w = if at == 0 && i < hop { 1.0 } else { *w };
            out[at + i] += w * v[from + i];
        }
        at += hop;
        let next = from + hop;
        let aim = ((at as f32 * speed) as usize).min(last);
        if next > last {
            from = aim;
            continue;
        }
        let of = &v[next..next + hop];
        let like = |start: usize, step: usize| -> f32 {
            let (mut dot, mut power) = (0.0f32, 1e-6f32);
            for i in (0..hop).step_by(step) {
                let x = v[start + i];
                dot += of[i] * x;
                power += x * x;
            }
            dot / power.sqrt()
        };
        let best = |range: Range<usize>, by: usize, step: usize| {
            range.step_by(by).map(|s| (like(s, step), s)).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(aim, |b| b.1)
        };
        let near = best(aim.saturating_sub(reach)..(aim + reach).min(last) + 1, skip / 2 + 1, skip);
        from = best(near.saturating_sub(skip)..(near + skip).min(last) + 1, 1, 2);
    }
    out.truncate(long);
    fade(&mut out, (0.003 * rate) as usize);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const RATE: f32 = 48_000.0;

    fn voice(ms: f32, hz: impl Fn(f32) -> f32) -> Vec<f32> {
        let n = (ms / 1000.0 * RATE) as usize;
        let mut phase = 0.0;
        (0..n)
            .map(|i| {
                phase += hz(i as f32 / n as f32) / RATE;
                (1..6).map(|k| (TAU * phase * k as f32).sin() / k as f32).sum::<f32>() * 0.3
            })
            .collect()
    }
    fn quiet(ms: f32) -> Vec<f32> {
        (0..(ms / 1000.0 * RATE) as usize).map(|i| if i % 2 == 0 { 0.0002 } else { -0.0002 }).collect()
    }
    fn turns(v: &[f32]) -> f32 {
        let step = (0.001 * RATE) as usize;
        let smooth: Vec<f32> = v.windows(step).map(|w| w.iter().sum::<f32>()).collect();
        smooth.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 / (v.len() as f32 / RATE)
    }

    #[test]
    fn a_clip_begins_with_the_voice() {
        let all = [quiet(90.0), voice(400.0, |_| 200.0), quiet(200.0)].concat();
        let part = heard(&all, RATE);
        let ms = |i: usize| i as f32 / RATE * 1000.0;
        assert!((70.0..=82.0).contains(&ms(part.start)), "{}", ms(part.start));
        assert!((545.0..=560.0).contains(&ms(part.end)), "{}", ms(part.end));
        let v = cut(&all, RATE);
        assert_eq!(v.len(), part.len());
        assert!(v[0].abs() < 1e-3 && v[v.len() - 1].abs() < 1e-3);
    }

    #[test]
    fn a_soft_beginning_is_kept() {
        let s: Vec<f32> = voice(80.0, |_| 5000.0).iter().map(|x| x * 0.03).collect();
        let all = [quiet(100.0), s, voice(300.0, |_| 200.0)].concat();
        assert!(heard(&all, RATE).start < (0.1 * RATE) as usize);
    }

    #[test]
    fn silence_and_nothing_are_left_alone() {
        assert_eq!(heard(&[], RATE), 0..0);
        assert_eq!(heard(&[0.0; 500], RATE), 0..500);
        assert!(cut(&[], RATE).is_empty());
        assert_eq!(slower(&[0.1; 40], 0.6, RATE).len(), 40);
    }

    #[test]
    fn slower_is_longer_and_keeps_the_pitch() {
        let v = voice(900.0, |x| 160.0 + 90.0 * x);
        for speed in [0.5, 0.65, 0.75, 1.5] {
            let s = slower(&v, speed, RATE);
            assert_eq!(s.len(), (v.len() as f32 / speed) as usize);
            for (a, b) in [(0.1, 0.3), (0.4, 0.6), (0.7, 0.9)] {
                let part = |v: &[f32]| turns(&v[(v.len() as f32 * a) as usize..(v.len() as f32 * b) as usize]);
                let (was, is) = (part(&v), part(&s));
                assert!((was - is).abs() / was < 0.06, "{speed}: {was} {is}");
            }
            let loud = |v: &[f32]| crate::dsp::rms(v);
            assert!((loud(&s) / loud(&v) - 1.0).abs() < 0.12, "{speed}: {} {}", loud(&s), loud(&v));
        }
    }
}
