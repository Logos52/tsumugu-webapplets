//! Small filters and a noise source shared by the modules.

use std::f32::consts::PI;

/// A repeatable random source (xorshift). The seed is fixed by the caller so that a
/// sound is the same every time it is made.
pub(crate) struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        // Xorshift never leaves zero, so a zero seed is replaced.
        Rng(if seed == 0 { 0x9e37_79b9 } else { seed })
    }
    /// Uniform from -1 to 1.
    pub fn uni(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
    /// Roughly normal with unit variance: the sum of three uniforms, each with variance 1/3.
    pub fn gauss(&mut self) -> f32 {
        self.uni() + self.uni() + self.uni()
    }
}

/// Two-pole resonator with unit gain at 0 Hz, used for formants in a cascade.
#[derive(Clone, Copy, Default)]
pub(crate) struct Pole {
    a: f32,
    b: f32,
    c: f32,
    y1: f32,
    y2: f32,
}

/// Coefficients of a unit-gain two-pole resonator.
fn pole_coef(hz: f32, bw: f32, rate: f32) -> (f32, f32, f32) {
    let r = (-PI * bw / rate).exp();
    let c = -r * r;
    let b = 2.0 * r * (2.0 * PI * hz / rate).cos();
    (1.0 - b - c, b, c)
}

impl Pole {
    pub fn set(&mut self, hz: f32, bw: f32, rate: f32) {
        (self.a, self.b, self.c) = pole_coef(hz, bw, rate);
    }
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.a * x + self.b * self.y1 + self.c * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Two-zero filter, the exact inverse of [`Pole`] at the same settings.
#[derive(Clone, Copy, Default)]
pub(crate) struct Zero {
    a: f32,
    b: f32,
    c: f32,
    x1: f32,
    x2: f32,
}

impl Zero {
    pub fn set(&mut self, hz: f32, bw: f32, rate: f32) {
        let (a, b, c) = pole_coef(hz, bw, rate);
        (self.a, self.b, self.c) = (1.0 / a, -b / a, -c / a);
    }
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.a * x + self.b * self.x1 + self.c * self.x2;
        self.x2 = self.x1;
        self.x1 = x;
        y
    }
}

/// General second-order filter.
#[derive(Clone, Copy, Default)]
pub(crate) struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    /// Band-pass with unit gain at the centre.
    pub fn band(hz: f32, q: f32, rate: f32) -> Self {
        let w = 2.0 * PI * hz / rate;
        let al = w.sin() / (2.0 * q);
        let a0 = 1.0 + al;
        Biquad { b: [al / a0, 0.0, -al / a0], a: [-2.0 * w.cos() / a0, (1.0 - al) / a0], ..Self::default() }
    }
    /// Low-pass with a flat pass band.
    pub fn low(hz: f32, rate: f32) -> Self {
        let w = 2.0 * PI * hz / rate;
        let al = w.sin() * std::f32::consts::FRAC_1_SQRT_2;
        let a0 = 1.0 + al;
        let k = (1.0 - w.cos()) / 2.0 / a0;
        Biquad { b: [k, 2.0 * k, k], a: [-2.0 * w.cos() / a0, (1.0 - al) / a0], ..Self::default() }
    }
    /// High-pass with a flat pass band.
    pub fn high(hz: f32, rate: f32) -> Self {
        let w = 2.0 * PI * hz / rate;
        let al = w.sin() * std::f32::consts::FRAC_1_SQRT_2;
        let a0 = 1.0 + al;
        let k = (1.0 + w.cos()) / 2.0 / a0;
        Biquad { b: [k, -2.0 * k, k], a: [-2.0 * w.cos() / a0, (1.0 - al) / a0], ..Self::default() }
    }
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Root mean square, 0 for an empty slice.
pub(crate) fn rms(v: &[f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
}

/// Scales so that the largest absolute value is `peak`. Silence is left alone.
pub(crate) fn set_peak(v: &mut [f32], peak: f32) {
    let top = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if top > 1e-9 {
        let g = peak / top;
        v.iter_mut().for_each(|x| *x *= g);
    }
}

/// Fades both ends to zero so that playback starts and stops without a click.
pub(crate) fn fade(v: &mut [f32], n: usize) {
    let n = n.min(v.len() / 2);
    let len = v.len();
    for i in 0..n {
        let g = 0.5 - 0.5 * (PI * i as f32 / n as f32).cos();
        v[i] *= g;
        v[len - 1 - i] *= g;
    }
}

/// Smallest sample rate the generators accept. Below this the formants do not fit.
const MIN_RATE: f32 = 8_000.0;

/// Replaces a rate that cannot be used (not finite, too low or too high) by a near one that can.
pub(crate) fn safe_rate(rate: f32) -> f32 {
    if rate.is_finite() { rate.clamp(MIN_RATE, 192_000.0) } else { 48_000.0 }
}
