use ts_audio::pitch::level;
use ts_core::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pause {
    peak: f32,
    loud: u32,
    last: f64,
}

impl Pause {
    pub fn hear(&mut self, level: f32, now: f64, silence_ms: f64) -> bool {
        self.peak = self.peak.max(level);
        if level > (self.peak * 0.3).max(0.05) {
            self.loud += 1;
            self.last = now;
        }
        self.loud >= 3 && now - self.last > silence_ms
    }
}

fn levels(r: &Recording, seconds: f32) -> Vec<f32> {
    r.samples.chunks((r.rate * seconds).max(1.0) as usize).map(level).collect()
}

const BAR: f32 = 0.05;

pub fn is_silent(r: &Recording) -> bool {
    levels(r, BAR).into_iter().fold(0.0, f32::max) < 0.004
}

pub fn bars(r: &Recording) -> Vec<(f64, f32)> {
    let all = levels(r, BAR);
    let top = all.iter().copied().fold(0.0, f32::max).max(0.001);
    all.iter().enumerate().map(|(i, v)| ((i as f64 * f64::from(BAR) * 1000.0).round(), v / top)).collect()
}

const WINDOW: f32 = 0.02;
const LONG_PAUSE: usize = 40;

fn loudest_part(levels: &[f32]) -> Option<(usize, usize)> {
    let gate = levels.iter().copied().fold(0.0, f32::max) * 0.1;
    let mut parts: Vec<(usize, usize, f32)> = Vec::new();
    for (i, l) in levels.iter().enumerate().filter(|(_, l)| **l > gate) {
        match parts.last_mut() {
            Some(p) if i - p.1 <= LONG_PAUSE => (p.1, p.2) = (i, p.2 + l),
            _ => parts.push((i, i, *l)),
        }
    }
    parts.into_iter().max_by(|a, b| a.2.total_cmp(&b.2)).map(|p| (p.0, p.1))
}

pub fn trim(r: &Recording) -> Recording {
    let Some((a, b)) = loudest_part(&levels(r, WINDOW)) else { return r.clone() };
    let window = (r.rate * WINDOW).max(1.0) as usize;
    let from = (a * window).saturating_sub((r.rate * 0.08) as usize);
    let to = ((b + 1) * window + (r.rate * 0.14) as usize).min(r.samples.len());
    Recording { rate: r.rate, samples: Rc::new(r.samples[from..to].to_vec()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 8000.0;

    fn sound(parts: &[(f32, f32)]) -> Recording {
        let tone = |(seconds, loud): &(f32, f32)| {
            let loud = *loud;
            (0..(seconds * RATE) as usize).map(move |i| (i as f32 * 0.2).sin() * loud).collect::<Vec<_>>()
        };
        Recording { rate: RATE, samples: Rc::new(parts.iter().flat_map(tone).collect()) }
    }

    #[test]
    fn a_pause_after_the_voice_ends_the_recording() {
        let mut p = Pause::default();
        assert!((0..20).all(|i| !p.hear(0.01, f64::from(i) * 100.0, 800.0)), "silence alone does not end it");
        assert!((20..30).all(|i| !p.hear(0.4, f64::from(i) * 100.0, 800.0)));
        assert!((30..38).all(|i| !p.hear(0.02, f64::from(i) * 100.0, 800.0)));
        assert!(p.hear(0.02, 3_800.0, 800.0));
    }

    #[test]
    fn a_click_before_the_word_and_noise_after_it_are_cut_off() {
        let word = trim(&sound(&[(0.02, 0.6), (1.2, 0.0), (0.5, 0.5), (1.2, 0.0), (0.05, 0.3)]));
        assert!((word.seconds() - 0.72).abs() < 0.05, "{}", word.seconds());
        assert!(!is_silent(&word));
    }

    #[test]
    fn silence_is_known_and_not_cut() {
        let quiet = sound(&[(0.5, 0.0)]);
        assert!(is_silent(&quiet));
        assert_eq!(trim(&quiet).samples.len(), quiet.samples.len());
        let b = bars(&sound(&[(0.5, 0.2), (0.5, 0.4)]));
        assert_eq!(b.len(), 20);
        assert!((b[2].1 - 0.5).abs() < 0.1 && (b[15].1 - 1.0).abs() < 0.1 && b[15].0 == 750.0);
    }
}
