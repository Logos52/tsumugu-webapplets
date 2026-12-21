use std::f32::consts::PI;

pub(crate) struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(if seed == 0 { 0x9e37_79b9 } else { seed })
    }

    pub fn uni(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    pub fn band(hz: f32, q: f32, rate: f32) -> Self {
        let w = 2.0 * PI * hz / rate;
        let al = w.sin() / (2.0 * q);
        let a0 = 1.0 + al;
        Biquad { b: [al / a0, 0.0, -al / a0], a: [-2.0 * w.cos() / a0, (1.0 - al) / a0], ..Self::default() }
    }

    pub fn low(hz: f32, rate: f32) -> Self {
        let w = 2.0 * PI * hz / rate;
        let al = w.sin() * std::f32::consts::FRAC_1_SQRT_2;
        let a0 = 1.0 + al;
        let k = (1.0 - w.cos()) / 2.0 / a0;
        Biquad { b: [k, 2.0 * k, k], a: [-2.0 * w.cos() / a0, (1.0 - al) / a0], ..Self::default() }
    }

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

pub(crate) fn rms(v: &[f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
}

pub(crate) fn set_peak(v: &mut [f32], peak: f32) {
    let top = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if top > 1e-9 {
        let g = peak / top;
        v.iter_mut().for_each(|x| *x *= g);
    }
}

pub(crate) fn fade(v: &mut [f32], n: usize) {
    let n = n.min(v.len() / 2);
    let len = v.len();
    for i in 0..n {
        let g = 0.5 - 0.5 * (PI * i as f32 / n as f32).cos();
        v[i] *= g;
        v[len - 1 - i] *= g;
    }
}

const MIN_RATE: f32 = 8_000.0;

pub(crate) fn safe_rate(rate: f32) -> f32 {
    if rate.is_finite() { rate.clamp(MIN_RATE, 192_000.0) } else { 48_000.0 }
}
