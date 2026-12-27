use ts_audio::pitch::level;
use ts_core::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pause {
    peak: f32,
    at: f64,
    loud: u32,
    last: f64,
}

const PEAK_HALVES_IN: f64 = 500.0;

impl Pause {
    pub fn hear(&mut self, level: f32, now: f64, silence_ms: f64) -> bool {
        let fallen = 0.5f64.powf((now - self.at).max(0.0) / PEAK_HALVES_IN) as f32;
        self.peak = (self.peak * fallen).max(level);
        self.at = now;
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
const KNOCK: usize = 3;

fn without_knocks(levels: &[f32]) -> Vec<f32> {
    let around = |i: usize| {
        let mut near: Vec<f32> =
            (0..=2 * KNOCK).map(|k| (i + k).checked_sub(KNOCK).and_then(|j| levels.get(j)).copied().unwrap_or(0.0)).collect();
        near.sort_by(f32::total_cmp);
        near[KNOCK]
    };
    (0..levels.len()).map(around).collect()
}

fn voiced(levels: &[f32]) -> Option<(usize, usize)> {
    let steady = without_knocks(levels);
    let gate = steady.iter().copied().fold(0.0, f32::max) * 0.1;
    let loud = |l: &f32| *l > gate;
    Some((steady.iter().position(loud)?, steady.iter().rposition(loud)?))
}

pub fn from_to(r: &Recording) -> Option<(f32, f32)> {
    voiced(&levels(r, WINDOW)).map(|(a, b)| (a as f32 * WINDOW, (b + 1) as f32 * WINDOW))
}

pub fn trim(r: &Recording) -> Recording {
    let Some((a, b)) = voiced(&levels(r, WINDOW)) else { return r.clone() };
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
    fn a_knock_does_not_end_the_recording_or_keep_it_open() {
        let ends = |knock: f64, voice: f32, until: f64| {
            let mut p = Pause::default();
            let level = |t: f64| {
                if t < knock {
                    0.8
                } else if (500.0..until).contains(&t) {
                    voice
                } else {
                    0.01
                }
            };
            (0..200).map(|i| f64::from(i) * 70.0).find(|t| p.hear(level(*t), *t, 1000.0))
        };
        for (knock, voice, until) in [(0.0, 0.2, 2_500.0), (70.0, 0.2, 2_500.0), (210.0, 0.2, 4_000.0), (210.0, 0.12, 4_000.0)] {
            let at = ends(knock, voice, until).expect("the pause after the voice ends it");
            assert!((until + 900.0..until + 1_200.0).contains(&at), "knock {knock}, voice {voice}: ended at {at}");
        }
    }

    #[test]
    fn a_pause_inside_the_speech_stays() {
        for pause in [0.6, 0.9, 2.0] {
            let all = trim(&sound(&[(0.3, 0.001), (1.5, 0.3), (pause, 0.001), (1.4, 0.3), (0.3, 0.001)]));
            assert!((all.seconds() - (2.9 + pause + 0.22)).abs() < 0.05, "{pause}: {}", all.seconds());
        }
        let soft = trim(&sound(&[(0.3, 0.001), (0.04, 0.5), (1.0, 0.001), (0.6, 0.03), (0.3, 0.001)]));
        assert!((soft.seconds() - 0.82).abs() < 0.05, "a soft voice after a knock: {}", soft.seconds());
    }

    #[test]
    fn a_click_before_the_word_and_noise_after_it_are_cut_off() {
        let word = trim(&sound(&[(0.02, 0.6), (1.2, 0.0), (0.5, 0.5), (1.2, 0.0), (0.05, 0.3)]));
        assert!((word.seconds() - 0.72).abs() < 0.05, "{}", word.seconds());
        let (from, to) = from_to(&word).unwrap();
        assert!((from - 0.08).abs() < 0.03 && (to - 0.58).abs() < 0.05, "{from} to {to}");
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
