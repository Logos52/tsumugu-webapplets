//! Two strips on the same scale of time: the syllables of the model, and under them the
//! loudness of the learner's voice.

use ts_kit::prelude::*;

const W: f32 = 600.0;
const H: f32 = 84.0;

fn x(ms: f64, span: f64) -> f32 {
    6.0 + (ms / span.max(1.0)).clamp(0.0, 1.0) as f32 * (W - 12.0)
}

/// One block for each syllable, a neutral one half as long. The part before `at` has been heard.
pub fn model<M>(tones: &[u8], ms: f64, span: f64, at: Option<f64>) -> Node<M> {
    const THICK: f32 = 34.0;
    let part = |t: &u8| if (1..=4).contains(t) { 1.0 } else { 0.5 };
    let all: f64 = tones.iter().map(part).sum();
    let mut ops = vec![Draw::line(vec![[6.0, H / 2.0], [W - 6.0, H / 2.0]], Ink::Line, 2.0)];
    let mut t = 0.0;
    for tone in tones {
        let (a, b) = (t, t + ms * part(tone) / all);
        t = b;
        let (from, to) = (x(a, span), x(b, span));
        let thick = THICK.min(to - from - 4.0).max(4.0);
        // The ends of a line are round, so it stops half its width early, and a little more
        // for the space between two blocks.
        let (l, r) = (from + thick / 2.0 + 2.0, to - thick / 2.0 - 2.0);
        let block = |from: f32, to: f32, ink| Draw::line(vec![[from, H / 2.0], [to.max(from + 0.5), H / 2.0]], ink, thick);
        ops.push(block(l, r, Ink::Faint).alpha(0.5));
        if let Some(at) = at.filter(|at| *at > a) {
            ops.push(block(l, r.min(x(at, span) - thick / 2.0), Ink::Accent));
        }
    }
    let n = tones.len();
    canvas(W, H, ops).class("strip-of-sound").aria(format!("The model: {n} {}", if n == 1 { "syllable" } else { "syllables" }))
}

/// The learner's voice as bars. The part after `at` has not been played yet.
pub fn mine<M>(bars: &[(f64, f32)], span: f64, at: Option<f64>) -> Node<M> {
    let mut ops = vec![Draw::line(vec![[6.0, H / 2.0], [W - 6.0, H / 2.0]], Ink::Line, 2.0)];
    for (t, level) in bars {
        let (x, h) = (x(*t, span), 2.0 + level.clamp(0.0, 1.0) * (H / 2.0 - 8.0));
        let later = at.is_some_and(|at| *t > at);
        ops.push(Draw::line(vec![[x, H / 2.0 - h], [x, H / 2.0 + h]], Ink::Seal, 7.0).alpha(if later { 0.35 } else { 1.0 }));
    }
    let what = if bars.is_empty() { "Your voice: nothing recorded yet" } else { "The loudness of your voice" };
    canvas(W, H, ops).class("strip-of-sound").aria(what)
}

/// How far the time for speaking has run, for a learner who does not record.
pub fn turn<M>(ms: f64, span: f64, at: Option<f64>) -> Node<M> {
    let mut ops = vec![Draw::line(vec![[6.0, H / 2.0], [W - 6.0, H / 2.0]], Ink::Line, 2.0)];
    ops.push(Draw::line(vec![[10.0, H / 2.0], [x(ms, span) - 4.0, H / 2.0]], Ink::Seal, 8.0).alpha(0.3));
    if let Some(at) = at {
        ops.push(Draw::line(vec![[10.0, H / 2.0], [x(at.min(ms), span).max(11.0) - 4.0, H / 2.0]], Ink::Seal, 8.0));
    }
    canvas(W, H, ops).class("strip-of-sound").aria("Time to speak")
}
