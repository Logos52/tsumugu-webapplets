//! Bitmaps for comparing written ink with a model. Only addition, multiplication, division and
//! square roots are used, so the same input gives the same score on every machine.

use ts_packs::StrokeData;

use crate::Pt;
use crate::path::{View, flatten, to_screen};

/// How far ink may be from the model and still count, as a share of the width of the bitmap.
/// It is about a third of the width of a printed stroke.
pub const TOLERANCE: f32 = 0.03;

/// A square bitmap of `n` by `n` pixels. Pixel `(0, 0)` is at the top left, and the centre of
/// pixel `(x, y)` is the point `[x + 0.5, y + 0.5]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask {
    n: usize,
    row_words: usize,
    words: Vec<u64>,
}

impl Mask {
    /// An empty bitmap.
    pub fn new(n: usize) -> Self {
        let row_words = n.div_ceil(64);
        Mask { n, row_words, words: vec![0; row_words * n] }
    }

    /// The filled outlines of a whole character in a bitmap with `pad` empty pixels on each side.
    pub fn from_strokes(data: &StrokeData, n: usize, pad: f32) -> Self {
        let view = View { size: n as f32, pad };
        let mut mask = Mask::new(n);
        for stroke in &data.strokes {
            let outline: Vec<Vec<Pt>> = flatten(stroke, 0.25 / view.scale()).iter().map(|line| to_screen(line, &view)).collect();
            // One stroke at a time: overlapping strokes must add ink, whatever their direction.
            mask.fill_path(&outline);
        }
        mask
    }

    /// Width and height in pixels.
    pub fn size(&self) -> usize {
        self.n
    }

    /// Whether a pixel is set. False outside the bitmap.
    pub fn get(&self, x: usize, y: usize) -> bool {
        x < self.n && y < self.n && self.words[y * self.row_words + x / 64] >> (x % 64) & 1 == 1
    }

    /// Sets a pixel. Does nothing outside the bitmap.
    pub fn set(&mut self, x: usize, y: usize) {
        if x < self.n && y < self.n {
            self.words[y * self.row_words + x / 64] |= 1 << (x % 64);
        }
    }

    /// Number of set pixels.
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Sets the pixels `from..to` of a row.
    fn set_run(&mut self, y: usize, from: usize, to: usize) {
        let to = to.min(self.n);
        let mut x = from;
        while x < to {
            let bit = x % 64;
            let len = (64 - bit).min(to - x);
            let bits = if len == 64 { u64::MAX } else { ((1 << len) - 1) << bit };
            self.words[y * self.row_words + x / 64] |= bits;
            x += len;
        }
    }

    /// Sets every pixel of a row whose centre is between two x positions.
    fn set_span(&mut self, y: usize, from: f32, to: f32) {
        // Conversion from f32 to usize stops at 0 for negative numbers.
        let first = (from - 0.5).ceil() as usize;
        let end = (to - 0.5).floor() + 1.0;
        self.set_run(y, first, end as usize);
    }

    /// Fills closed outlines, taken together, by the non-zero rule. A pixel is set when its
    /// centre is inside. Outlines with points that are not finite are skipped.
    pub fn fill_path(&mut self, outline: &[Vec<Pt>]) {
        let mut edges: Vec<(Pt, Pt, i32)> = Vec::new();
        for line in outline {
            if line.iter().flatten().any(|v| !v.is_finite()) {
                continue;
            }
            for (i, &a) in line.iter().enumerate() {
                let b = line[(i + 1) % line.len()];
                if a[1] < b[1] {
                    edges.push((a, b, 1));
                } else if a[1] > b[1] {
                    edges.push((b, a, -1));
                }
            }
        }
        let mut crossings: Vec<(f32, i32)> = Vec::new();
        for y in 0..self.n {
            let cy = y as f32 + 0.5;
            crossings.clear();
            for (a, b, way) in &edges {
                if a[1] <= cy && cy < b[1] {
                    let x = a[0] + (cy - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                    crossings.push((x, *way));
                }
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            let mut start = 0.0;
            for (x, way) in &crossings {
                if winding == 0 {
                    start = *x;
                }
                winding += way;
                if winding == 0 {
                    self.set_span(y, start, *x);
                }
            }
        }
    }

    /// Draws a line with round ends and joins. One point draws a disc. A pixel is set when its
    /// centre is within half of `width` of the line.
    pub fn stroke_line(&mut self, points: &[Pt], width: f32) {
        let r = width / 2.0;
        if points.is_empty() || !r.is_finite() || r <= 0.0 {
            return;
        }
        let last = points.len() - 1;
        for i in 0..last.max(1) {
            let (a, b) = (points[i], points[(i + 1).min(last)]);
            if a.iter().chain(&b).any(|v| !v.is_finite()) {
                continue;
            }
            let top = (a[1].min(b[1]) - r).floor() as usize;
            let bottom = ((a[1].max(b[1]) + r).ceil().max(0.0) as usize).min(self.n);
            let left = (a[0].min(b[0]) - r).floor() as usize;
            let right = ((a[0].max(b[0]) + r).ceil().max(0.0) as usize).min(self.n);
            for y in top..bottom {
                for x in left..right {
                    let p = [x as f32 + 0.5, y as f32 + 0.5];
                    if crate::geom::segment_distance(p, a, b) <= r {
                        self.set(x, y);
                    }
                }
            }
        }
    }

    /// The bitmap with every set pixel grown to a disc of the given radius in pixels.
    pub fn dilate(&self, radius: f32) -> Mask {
        let mut out = self.clone();
        if !radius.is_finite() || radius < 1.0 {
            return out;
        }
        let r = radius.min(self.n as f32);
        let reach: Vec<usize> = (0..=r as usize).map(|dy| (r * r - (dy * dy) as f32).sqrt() as usize).collect();
        for y in 0..self.n {
            let mut x = 0;
            while x < self.n {
                if !self.get(x, y) {
                    x += 1;
                    continue;
                }
                let start = x;
                while self.get(x, y) {
                    x += 1;
                }
                for (dy, dx) in reach.iter().enumerate() {
                    let (from, to) = (start.saturating_sub(*dx), x + dx);
                    if let Some(up) = y.checked_sub(dy) {
                        out.set_run(up, from, to);
                    }
                    if y + dy < self.n {
                        out.set_run(y + dy, from, to);
                    }
                }
            }
        }
        out
    }

    /// Number of pixels set in both bitmaps, which must have the same size.
    fn common(&self, other: &Mask) -> usize {
        let pairs = self.words.iter().zip(&other.words);
        pairs.map(|(a, b)| (a & b).count_ones() as usize).sum()
    }

    /// The bitmap at another size, taking the nearest pixel.
    fn resized(&self, n: usize) -> Mask {
        let mut out = Mask::new(n);
        for y in 0..n {
            for x in 0..n {
                if self.get((2 * x + 1) * self.n / (2 * n), (2 * y + 1) * self.n / (2 * n)) {
                    out.set(x, y);
                }
            }
        }
        out
    }

    /// Left, top, right and bottom edges of the set pixels.
    fn bounds(&self) -> Option<[f32; 4]> {
        let mut b: Option<[usize; 4]> = None;
        for y in 0..self.n {
            for x in 0..self.n {
                if self.get(x, y) {
                    let [l, t, r, _] = b.unwrap_or([x, y, x, y]);
                    b = Some([l.min(x), t, r.max(x), y]);
                }
            }
        }
        b.map(|[l, t, r, d]| [l as f32, t as f32, (r + 1) as f32, (d + 1) as f32])
    }
}

/// How well ink agrees with a model. The shares are from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Overlap {
    /// Pixels in both, divided by pixels in either, without any tolerance.
    pub iou: f32,
    /// Share of the model that has ink on it or within the tolerance.
    pub covered: f32,
    /// Share of the ink that is on the model or within the tolerance.
    pub inside: f32,
    /// Similarity of the two bounding boxes in centre, width and height.
    pub proportion: f32,
    /// 0 to 100. See [`overlap`].
    pub score: u8,
}

/// Compares ink with a model.
///
/// The model is grown by [`TOLERANCE`] times the bitmap width before `inside` is measured, and
/// the ink is grown by the same amount before `covered` is measured.
///
/// `proportion` is the product of three numbers: the smaller width divided by the larger, the
/// same for height, and 1 minus the distance between the box centres divided by half of the
/// bitmap width.
///
/// `score` is `100 * f * (0.7 + 0.3 * proportion)`, rounded, where `f` is the harmonic mean of
/// `covered` and `inside`. A page filled with ink covers the model but has a low `inside`, so
/// it scores low. When either bitmap is empty everything is 0. Ink of another size is scaled
/// to the size of the model first.
pub fn overlap(model: &Mask, ink: &Mask) -> Overlap {
    let scaled;
    let ink = if ink.n == model.n {
        ink
    } else {
        scaled = ink.resized(model.n);
        &scaled
    };
    let (Some(a), Some(b)) = (model.bounds(), ink.bounds()) else {
        return Overlap::default();
    };
    let n = model.n as f32;
    let (model_count, ink_count) = (model.count(), ink.count());
    let both = model.common(ink);
    let share = |part: usize, whole: usize| part as f32 / whole as f32;
    let grow = TOLERANCE * n;
    let covered = share(model.common(&ink.dilate(grow)), model_count);
    let inside = share(ink.common(&model.dilate(grow)), ink_count);

    let alike = |p: f32, q: f32| p.min(q) / p.max(q);
    let dx = (a[0] + a[2] - b[0] - b[2]) / 2.0;
    let dy = (a[1] + a[3] - b[1] - b[3]) / 2.0;
    let place = (1.0 - (dx * dx + dy * dy).sqrt() / (n / 2.0)).max(0.0);
    let proportion = alike(a[2] - a[0], b[2] - b[0]) * alike(a[3] - a[1], b[3] - b[1]) * place;

    let f = if covered + inside > 0.0 { 2.0 * covered * inside / (covered + inside) } else { 0.0 };
    Overlap {
        iou: share(both, model_count + ink_count - both),
        covered,
        inside,
        proportion,
        score: (100.0 * f * (0.7 + 0.3 * proportion)).round() as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(a: f32, b: f32) -> Vec<Pt> {
        vec![[a, a], [b, a], [b, b], [a, b]]
    }

    #[test]
    fn fill_covers_pixel_centres() {
        let mut m = Mask::new(100);
        m.fill_path(&[square(10.0, 80.0)]);
        assert_eq!(m.count(), 70 * 70);
        assert!(m.get(10, 10) && m.get(79, 79) && !m.get(80, 79) && !m.get(9, 10));
        let mut part = Mask::new(10);
        part.fill_path(&[square(0.6, 2.4)]);
        assert_eq!(part.count(), 1);
    }

    #[test]
    fn fill_uses_the_non_zero_rule() {
        let mut inner = square(30.0, 50.0);
        let mut same = Mask::new(100);
        same.fill_path(&[square(10.0, 80.0), inner.clone()]);
        assert_eq!(same.count(), 4900);
        inner.reverse();
        let mut ring = Mask::new(100);
        ring.fill_path(&[square(10.0, 80.0), inner]);
        assert_eq!(ring.count(), 4900 - 400);
    }

    #[test]
    fn shapes_outside_the_bitmap_are_cut() {
        let mut m = Mask::new(70);
        m.fill_path(&[square(-50.0, 500.0)]);
        assert_eq!(m.count(), 4900);
        let mut out = Mask::new(70);
        out.fill_path(&[square(-50.0, -10.0), square(90.0, 99.0), vec![[f32::NAN, 1.0]; 3]]);
        out.stroke_line(&[[-40.0, -40.0], [-30.0, -90.0]], 10.0);
        out.stroke_line(&[[400.0, 40.0], [300.0, 90.0]], 10.0);
        assert_eq!(out.count(), 0);
        let mut none = Mask::new(0);
        none.fill_path(&[square(0.0, 5.0)]);
        assert_eq!(none.count(), 0);
    }

    #[test]
    fn line_has_width_and_round_ends() {
        let mut m = Mask::new(100);
        m.stroke_line(&[[20.0, 50.0], [80.0, 50.0]], 10.0);
        assert!(m.get(50, 45) && m.get(50, 54) && !m.get(50, 44) && !m.get(50, 55));
        assert!(m.get(16, 50) && !m.get(14, 50) && !m.get(15, 46));
        let mut dot = Mask::new(100);
        dot.stroke_line(&[[50.0, 50.0]], 20.0);
        let area = std::f32::consts::PI * 100.0;
        assert!((dot.count() as f32 - area).abs() < 12.0);
    }

    #[test]
    fn dilation_matches_distance() {
        let mut m = Mask::new(130);
        m.set(64, 64);
        m.set(2, 120);
        let d = m.dilate(7.5);
        for y in 0..130_i32 {
            for x in 0..130_i32 {
                let near = [(64, 64), (2, 120)].iter().any(|(a, b)| ((x - a).pow(2) + (y - b).pow(2)) as f32 <= 7.5 * 7.5);
                assert_eq!(d.get(x as usize, y as usize), near, "{x} {y}");
            }
        }
    }

    #[test]
    fn overlap_numbers() {
        let mut a = Mask::new(200);
        a.fill_path(&[square(50.0, 150.0)]);
        let same = overlap(&a, &a);
        assert_eq!((same.iou, same.covered, same.inside, same.proportion), (1.0, 1.0, 1.0, 1.0));
        assert_eq!(same.score, 100);

        // Half of the model, exactly.
        let mut half = Mask::new(200);
        half.fill_path(&[vec![[50.0, 50.0], [100.0, 50.0], [100.0, 150.0], [50.0, 150.0]]]);
        let o = overlap(&a, &half);
        assert_eq!((o.iou, o.inside), (0.5, 1.0));
        // The tolerance of 6 pixels adds 6 of the 100 columns.
        assert!((o.covered - 0.56).abs() < 0.001);
        // Same height, half the width, and the centres are 25 of 100 pixels apart.
        assert!((o.proportion - 0.375).abs() < 0.001);

        let mut full = Mask::new(200);
        full.fill_path(&[square(0.0, 200.0)]);
        assert!(overlap(&a, &full).score < 45);
        assert_eq!(overlap(&a, &Mask::new(200)), Overlap::default());
        assert_eq!(overlap(&Mask::new(200), &a), Overlap::default());
    }

    #[test]
    fn ink_of_another_size_is_scaled() {
        let (mut a, mut b) = (Mask::new(200), Mask::new(100));
        a.fill_path(&[square(50.0, 150.0)]);
        b.fill_path(&[square(25.0, 75.0)]);
        assert_eq!(overlap(&a, &b).score, 100);
    }
}
