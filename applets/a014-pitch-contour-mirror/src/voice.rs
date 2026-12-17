//! What to do with the sound from the microphone before it is measured.

use ts_kit::prelude::*;

/// Notices that the learner has finished speaking, from the loudness that arrives several
/// times a second, so that one press is enough for a recording.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pause {
    peak: f32,
    loud: u32,
    last: f64,
}

impl Pause {
    /// Silence after the word that ends the recording.
    pub const AFTER_MS: f64 = 800.0;

    /// Returns true once there was a voice and then a pause.
    pub fn hear(&mut self, level: f32, now: f64) -> bool {
        self.peak = self.peak.max(level);
        if level > (self.peak * 0.3).max(0.05) {
            self.loud += 1;
            self.last = now;
        }
        self.loud >= 3 && now - self.last > Self::AFTER_MS
    }
}

/// Finds the voice: of the stretches between longer pauses, the one with the most sound in it.
/// A click at the start or a noise in the room afterwards is left out.
fn main_part(levels: &[f32], pause: usize) -> Option<(usize, usize)> {
    let gate = levels.iter().copied().fold(0.0, f32::max) * 0.1;
    let mut parts: Vec<(usize, usize, f32)> = Vec::new();
    for (i, l) in levels.iter().enumerate().filter(|(_, l)| **l > gate) {
        match parts.last_mut() {
            Some(p) if i - p.1 <= pause => (p.1, p.2) = (i, p.2 + l),
            _ => parts.push((i, i, *l)),
        }
    }
    parts.into_iter().max_by(|a, b| a.2.total_cmp(&b.2)).map(|p| (p.0, p.1))
}

/// Cuts what comes before and after the voice, so that playing it starts at once.
pub fn trim(r: &Recording) -> Recording {
    let win = (r.rate * 0.02).max(1.0) as usize;
    let levels: Vec<f32> = r.samples.chunks(win).map(ts_kit::audio::pitch::level).collect();
    let Some((a, b)) = main_part(&levels, 30) else { return r.clone() };
    let from = (a * win).saturating_sub((r.rate * 0.1) as usize);
    let to = ((b + 1) * win + (r.rate * 0.16) as usize).min(r.samples.len());
    Recording { rate: r.rate, samples: Rc::new(r.samples[from..to].to_vec()) }
}
