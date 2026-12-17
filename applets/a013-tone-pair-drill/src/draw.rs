//! Pairs of tones as lines: small in the grid, and large on five lines that stand for five
//! heights. For a word whose tone changes in speech, the line of the dictionary tone bends
//! into the line of the spoken tone.

use crate::words::Pair;
use ts_kit::audio::contour;
use ts_kit::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    /// The right answer, from left to right.
    Spoken,
    /// The wrong answer, from left to right.
    Yours,
    /// From the dictionary tones to the spoken tones.
    Bend,
}

/// What is being drawn now and how much of it is done, 0 to 1. Nothing means all is drawn.
#[derive(Default)]
pub struct Pen {
    now: Option<(Stroke, f64, f64)>,
    part: f32,
}

impl Pen {
    pub fn draw(&mut self, what: Stroke, now: f64, ms: f64) {
        self.now = Some((what, now, ms));
        self.part = 0.0;
    }
    pub fn moves(&self) -> bool {
        self.now.is_some()
    }
    pub fn tick(&mut self, now: f64) {
        if let Some((_, since, ms)) = self.now {
            self.part = ((now - since) / ms).clamp(0.0, 1.0) as f32;
            if self.part >= 1.0 {
                self.now = None;
            }
        }
    }
    fn part(&self, what: Stroke) -> f32 {
        match self.now {
            Some((w, _, _)) if w == what => self.part,
            _ => 1.0,
        }
    }
}

/// The shape of a pair in the colour of the text around it.
pub fn shape<M>(p: Pair) -> Node<M> {
    let d: String = contour::word(&p)
        .iter()
        .map(|s| {
            // A small space between the syllables keeps them apart.
            let at = s.pts.iter().map(|[x, y]| {
                let x = s.start + (x - s.start) * 0.88;
                format!("{:.1} {:.1}", 4.0 + x * 42.0, 22.0 - (y - 1.0) * 4.6)
            });
            format!("M{}", at.collect::<Vec<_>>().join("L"))
        })
        .collect();
    svg(48.0, 26.0).class("shape").hidden_from_readers().kid(sv("path").attr("d", d))
}

/// The word on five lines. `before` holds the dictionary tones when they are not the spoken
/// ones, `yours` a wrong answer.
pub fn chart<M>(spoken: Pair, before: Option<Pair>, yours: Option<Pair>, pen: &Pen) -> Node<M> {
    const W: f32 = 420.0;
    const H: f32 = 138.0;
    const LEFT: f32 = 46.0;
    let at = |p: &Pt| [LEFT + 16.0 + p[0] * (W - LEFT - 32.0), 100.0 - (p[1] - 1.0) * 21.0];
    let mut ops: Vec<Draw> = (1..=5)
        .map(|l| {
            let y = at(&[0.0, l as f32])[1];
            Draw::line(vec![[LEFT, y], [W - 2.0, y]], Ink::Grid, 1.0).alpha(0.6)
        })
        .collect();
    ops.push(Draw::text([LEFT - 8.0, at(&[0.0, 5.0])[1]], "high", 14.0, Ink::Muted).align(Align::Right));
    ops.push(Draw::text([LEFT - 8.0, at(&[0.0, 1.0])[1]], "low", 14.0, Ink::Muted).align(Align::Right));

    let cut = |p: Pair, part: f32| -> Vec<Vec<Pt>> {
        let lines = contour::word(&p).into_iter().map(|s| s.pts.iter().filter(|p| p[0] <= part + 1e-3).map(at).collect::<Vec<Pt>>());
        lines.filter(|l| l.len() > 1).collect()
    };
    let dashes = |l: Vec<Pt>, ink: Ink| Draw::dashed(l, ink, 4.0, 8.0, 7.0);
    ops.extend(before.into_iter().flat_map(|p| cut(p, 1.0)).map(|l| dashes(l, Ink::Muted)));
    ops.extend(yours.into_iter().flat_map(|p| cut(p, pen.part(Stroke::Yours))).map(|l| dashes(l, Ink::Bad)));

    let bend = pen.part(Stroke::Bend);
    let from = contour::word(&before.unwrap_or(spoken));
    for (a, b) in from.iter().zip(contour::word(&spoken)) {
        let k = bend * bend * (3.0 - 2.0 * bend);
        let pts = a.pts.iter().zip(&b.pts).map(|(p, q)| [q[0], p[1] + (q[1] - p[1]) * k]);
        let pts: Vec<Pt> = pts.filter(|p| p[0] <= pen.part(Stroke::Spoken) + 1e-3).map(|p| at(&p)).collect();
        if pts.len() > 1 {
            ops.push(Draw::line(pts, Ink::Ok, 8.0));
        }
    }
    for (s, t) in contour::word(&spoken).iter().zip(spoken) {
        let x = at(&[(s.start + s.end) / 2.0, 1.0])[0];
        let name = if t < 5 { format!("tone {t}") } else { "neutral".into() };
        ops.push(Draw::text([x, H - 18.0], name, 15.0, Ink::Ok));
    }
    canvas(W, H, ops).class("lines")
}
