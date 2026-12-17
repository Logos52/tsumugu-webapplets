//! Tones as lines: small on a button, and large on five lines that stand for five heights.

use ts_kit::audio::contour;
use ts_kit::prelude::*;

/// Which of the two curves the pen draws.
pub const RIGHT: usize = 0;
pub const YOURS: usize = 1;

/// How much of each curve is visible, 0 to 1, and the curve that is being drawn now.
pub struct Pen {
    part: [f32; 2],
    now: Option<(usize, f64, f64)>,
}

impl Default for Pen {
    fn default() -> Self {
        Pen { part: [1.0; 2], now: None }
    }
}

impl Pen {
    /// Starts to draw a curve from its beginning. It takes `ms` milliseconds.
    pub fn draw(&mut self, which: usize, now: f64, ms: f64) {
        self.part = [1.0; 2];
        self.part[which] = 0.0;
        self.now = Some((which, now, ms));
    }
    pub fn moves(&self) -> bool {
        self.now.is_some()
    }
    pub fn tick(&mut self, now: f64) {
        if let Some((which, since, ms)) = self.now {
            let x = ((now - since) / ms).clamp(0.0, 1.0) as f32;
            self.part[which] = x;
            if x >= 1.0 {
                self.now = None;
            }
        }
    }
}

/// The points of the syllables, each as its own line. A neutral syllable alone is short.
fn lines(tones: &[u8]) -> Vec<Vec<Pt>> {
    if tones == [5] {
        return vec![vec![[0.36, 3.0], [0.64, 3.0]]];
    }
    contour::word(tones).into_iter().map(|s| s.pts).collect()
}

/// The shape of a tone in the colour of the text around it.
pub fn shape<M>(tones: &[u8]) -> Node<M> {
    let d: String = lines(tones)
        .iter()
        .map(|l| {
            let at = l.iter().map(|[x, y]| format!("{:.1} {:.1}", 5.0 + x * 38.0, 31.0 - (y - 1.0) * 6.5));
            format!("M{}", at.collect::<Vec<_>>().join("L"))
        })
        .collect();
    svg(48.0, 36.0).class("shape").hidden_from_readers().kid(sv("path").attr("d", d))
}

/// The syllables in writing, for example "ㄇㄚˇ" or "mǎ".
pub fn reading(syl: &[Syl], ruby: Ruby) -> String {
    syl.iter().map(|s| if ruby == Ruby::Pinyin { s.pinyin() } else { s.zhuyin() }).collect::<Vec<_>>().join(" ")
}

/// The sound on five lines. `yours` is a wrong answer, drawn with dashes. It differs from the
/// sound only in the last syllable.
pub fn chart<M>(tones: &[u8], yours: Option<&[u8]>, pen: &Pen) -> Node<M> {
    const W: f32 = 420.0;
    const H: f32 = 178.0;
    const LEFT: f32 = 46.0;
    let at = |p: &Pt| [LEFT + 18.0 + p[0] * (W - LEFT - 36.0), H - 22.0 - (p[1] - 1.0) / 4.0 * (H - 44.0)];
    let mut ops: Vec<Draw> = (1..=5)
        .map(|l| {
            let y = at(&[0.0, l as f32])[1];
            Draw::line(vec![[LEFT, y], [W - 2.0, y]], Ink::Grid, 1.0).alpha(0.6)
        })
        .collect();
    ops.push(Draw::text([LEFT - 8.0, at(&[0.0, 5.0])[1]], "high", 14.0, Ink::Muted).align(Align::Right));
    ops.push(Draw::text([LEFT - 8.0, at(&[0.0, 1.0])[1]], "low", 14.0, Ink::Muted).align(Align::Right));
    let shown = |l: &[Pt], part: f32| -> Vec<Pt> { l.iter().filter(|p| p[0] <= part + 1e-3).map(at).collect() };
    if let Some(l) = yours.map(lines).and_then(|v| v.into_iter().last()) {
        let pts = shown(&l, pen.part[YOURS]);
        if pts.len() > 1 {
            ops.push(Draw::dashed(pts, Ink::Bad, 5.0, 9.0, 8.0));
        }
    }
    let all = lines(tones);
    for (i, l) in all.iter().enumerate() {
        let pts = shown(l, pen.part[RIGHT]);
        if pts.len() > 1 {
            ops.push(Draw::line(pts, if i + 1 == all.len() { Ink::Ok } else { Ink::Faint }, 8.0));
        }
    }
    canvas(W, H, ops).class("lines")
}
