use crate::Pt;

const DRY: f32 = 0.012;
const SPREAD: f32 = 0.21;
const AIR: f32 = 0.0065;
const SETTLE: f32 = 0.035;
const HOLD: f32 = 0.10;

#[derive(Clone, Debug)]
pub struct Paper {
    n: usize,
    side: f32,
    fiber: Vec<f32>,
    wet: Vec<f32>,
    ink: Vec<f32>,
    dry: Vec<f32>,
    next: (Vec<f32>, Vec<f32>),
    area: Option<[usize; 4]>,
}

fn grain(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) & 0xFFFF) as f32 / 65535.0
}

fn smooth_grain(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - i), ease(y - j));
    let at = |a: i32, b: i32| grain(i as i32 + a, j as i32 + b);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * u;
    let low = at(0, 1) + (at(1, 1) - at(0, 1)) * u;
    top + (low - top) * v
}

impl Paper {
    pub fn new(n: usize, side: f32) -> Paper {
        let all = n * n;
        let fiber = (0..all)
            .map(|k| {
                let (x, y) = ((k % n) as f32, (k / n) as f32);
                let long = smooth_grain(x * 0.09 + y * 0.03, y * 0.42) * 0.5 + smooth_grain(x * 0.40, y * 0.10 - x * 0.05 + 90.0) * 0.5;
                let fine = smooth_grain(x * 0.7 + 40.0, y * 0.7);
                (0.18 + 1.05 * (long * 0.7 + fine * 0.3)).clamp(0.05, 1.0)
            })
            .collect();
        let none = || vec![0.0; all];
        Paper { n, side, fiber, wet: none(), ink: none(), dry: none(), next: (none(), none()), area: None }
    }

    pub fn clear(&mut self) {
        for of in [&mut self.wet, &mut self.ink, &mut self.dry, &mut self.next.0, &mut self.next.1] {
            of.fill(0.0);
        }
        self.area = None;
    }

    pub fn is_wet(&self) -> bool {
        self.area.is_some()
    }

    pub fn lay(&mut self, at: Pt, radius: f32, water: f32) {
        let k = self.n as f32 / self.side;
        let (cx, cy, r) = (at[0] * k, at[1] * k, (radius * k).max(0.4));
        let last = self.n as f32 - 2.0;
        if !(cx.is_finite() && cy.is_finite() && r.is_finite()) || cx + r < 1.0 || cy + r < 1.0 || cx - r > last || cy - r > last {
            return;
        }
        let from = |c: f32| (c - r - 1.0).clamp(1.0, last) as usize;
        let to = |c: f32| (c + r + 1.0).clamp(1.0, last) as usize;
        let (x0, x1, y0, y1) = (from(cx), to(cx), from(cy), to(cy));
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let cover = (r - d + 0.5).clamp(0.0, 1.0);
                if cover > 0.0 {
                    let i = y * self.n + x;
                    self.wet[i] = (self.wet[i] + cover * water * 0.5).min(water.max(self.wet[i]));
                    self.ink[i] = self.ink[i].max(cover);
                    self.dry[i] = self.dry[i].max(cover * 0.86);
                }
            }
        }
        let [a, b, c, d] = self.area.unwrap_or([x0, y0, x1, y1]);
        self.area = Some([a.min(x0), b.min(y0), c.max(x1), d.max(y1)]);
    }

    pub fn step(&mut self) {
        let Some([x0, y0, x1, y1]) = self.area else { return };
        let (n, last) = (self.n, self.n - 2);
        let (x0, y0, x1, y1) = (x0.saturating_sub(1).max(1), y0.saturating_sub(1).max(1), (x1 + 1).min(last), (y1 + 1).min(last));
        let mut left: Option<[usize; 4]> = None;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let i = y * n + x;
                let (w, mine) = (self.wet[i], self.fiber[i]);
                let mut water = w;
                let mut ink = self.ink[i];
                for j in [i - 1, i + 1, i - n, i + n] {
                    let other = self.wet[j];
                    let way = SPREAD * mine.min(self.fiber[j]);
                    if other > w && (w > 0.0 || other > HOLD) {
                        let flow = (other - w) * way;
                        water += flow;
                        ink += self.ink[j] * (flow / other).min(0.25) * 0.8;
                    } else if w > other && (other > 0.0 || w > HOLD) {
                        let flow = (w - other) * way;
                        water -= flow;
                        ink -= self.ink[i] * (flow / w).min(0.25) * 0.8;
                    }
                }
                water -= AIR;
                if water <= DRY {
                    self.dry[i] = (self.dry[i] + ink.max(0.0) * (1.0 - self.dry[i])).min(1.0);
                    (self.next.0[i], self.next.1[i]) = (0.0, 0.0);
                    continue;
                }
                let settles = ink.max(0.0) * SETTLE;
                self.dry[i] = (self.dry[i] + settles * (1.0 - self.dry[i])).min(1.0);
                (self.next.0[i], self.next.1[i]) = (water, (ink - settles).max(0.0));
                let [a, b, c, d] = left.unwrap_or([x, y, x, y]);
                left = Some([a.min(x), b.min(y), c.max(x), d.max(y)]);
            }
        }
        for y in y0..=y1 {
            let row = y * n + x0..=y * n + x1;
            self.wet[row.clone()].copy_from_slice(&self.next.0[row.clone()]);
            self.ink[row.clone()].copy_from_slice(&self.next.1[row]);
        }
        self.area = left;
    }

    pub fn dots(&self) -> Vec<u8> {
        let shade = |(dry, ink): (&f32, &f32)| (((dry + ink * (1.0 - dry) * 0.9) * 1.04).clamp(0.0, 1.0) * 255.0) as u8;
        self.dry.iter().zip(&self.ink).map(shade).collect()
    }

    pub fn size(&self) -> usize {
        self.n
    }

    pub fn keep(&self) -> Vec<u8> {
        let all = self.dry.iter().zip(&self.ink);
        all.map(|(d, i)| ((d + i * (1.0 - d)).clamp(0.0, 1.0) * 255.0) as u8).collect()
    }

    pub fn back(&mut self, to: &[u8]) {
        self.clear();
        self.dry.iter_mut().zip(to).for_each(|(d, t)| *d = f32::from(*t) / 255.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(p: &Paper) -> usize {
        p.dots().iter().filter(|d| **d > 20).count()
    }

    fn drop(water: f32) -> (usize, usize, usize) {
        let mut p = Paper::new(96, 96.0);
        p.lay([48.0, 48.0], 9.0, water);
        let before = wide(&p);
        let mut steps = 0;
        while p.is_wet() && steps < 2000 {
            p.step();
            steps += 1;
        }
        (before, wide(&p), steps)
    }

    #[test]
    fn ink_spreads_and_then_dries() {
        let (before, after, steps) = drop(1.0);
        assert!(after as f32 > before as f32 * 1.25, "{before} {after}");
        assert!((40..400).contains(&steps), "{steps}");
    }

    #[test]
    fn more_water_spreads_further() {
        assert!(drop(1.3).1 > drop(0.5).1);
    }

    #[test]
    fn the_paper_goes_back_to_what_it_was() {
        let mut p = Paper::new(64, 64.0);
        p.lay([20.0, 20.0], 6.0, 1.0);
        let was = p.keep();
        p.lay([44.0, 44.0], 6.0, 1.0);
        p.back(&was);
        assert_eq!(p.keep(), was);
        assert!(!p.is_wet());
        p.lay([f32::NAN, 3.0], 6.0, 1.0);
        p.lay([-90.0, 900.0], 6.0, 1.0);
        p.step();
        assert!(!p.is_wet());
    }
}
