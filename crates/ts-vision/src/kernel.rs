//! The inner loops. Each function works out some items of one step, so that the work can stop
//! between two calls. All of them follow the arithmetic of TFLite's reference code exactly.

use std::ops::Range;

use crate::graph::{Add, Conv, Window, times_once};
use crate::lanes::{self, Four, add_each, add_products, all, four, numbers, sixteen, totals};

/// Bytes that count as one item where each byte of the output is worked out on its own.
pub const ROW: usize = 16;

/// Bytes in groups of sixteen.
type Runs<'a> = &'a [[u8; 16]];

/// `count` runs from `at` on. The buffers have spare bytes at the end, so that a run can go past
/// the last pixel.
fn runs(b: &[u8], at: usize, count: usize) -> Runs<'_> {
    b[at..at + count * 16].as_chunks().0
}

/// Turns the sums of one pixel into its output bytes. They are at `first`, `first + step` and so on.
///
/// The factors differ in each round of this loop. With a loop over pixels inside a loop over
/// channels they would not, and the compiler would widen them once, outside the loop, and then
/// multiply 64-bit numbers, which is slower.
fn finish(c: &Conv, sums: &[Four], first: usize, step: usize, output: &mut [u8]) {
    let zero = all(c.zero);
    for ((sum, s), y) in sums.iter().skip(first).step_by(step).zip(&c.scales).zip(output.as_chunks_mut().0) {
        let x = lanes::times(lanes::add(*sum, four(&s.bias)), four(&s.by), four(&s.pow));
        *y = lanes::bytes(lanes::add(x, zero));
    }
}

/// The places in the input that the window covers for one output pixel, row by row. `None` is
/// outside the image.
fn window(w: &Window, item: usize) -> impl Iterator<Item = Option<usize>> {
    let (top, left) = (item / w.output[1] * w.stride[0], item % w.output[1] * w.stride[1]);
    (top..top + w.size[0]).flat_map(move |y| {
        (left..left + w.size[1]).map(move |x| {
            let (y, x) = (y.checked_sub(w.before[0])?, x.checked_sub(w.before[1])?);
            (y < w.input[0] && x < w.input[1]).then_some((y * w.input[1] + x) * w.channels)
        })
    })
}

pub fn map(table: &[u8; 256], input: &[u8], output: &mut [u8], items: Range<usize>) {
    let all = items.start * ROW..items.end * ROW;
    for (x, y) in input[all.clone()].iter().zip(&mut output[all]) {
        *y = table[usize::from(*x)];
    }
}

pub fn conv(c: &Conv, input: &[u8], output: &mut [u8], items: Range<usize>) {
    let (w, outs) = (&c.window, c.scales.len() * 4);
    let count = (w.size[0] * w.size[1] * w.channels).div_ceil(16);
    // The input bytes of each output pixel in one piece. With a window of one pixel they are so
    // already.
    let mut patches = vec![];
    let (input, step) = if w.size == [1, 1] && w.stride == [1, 1] {
        (&input[items.start * w.channels..], w.channels)
    } else {
        patches.resize(items.len() * count * 16, 0);
        for (item, patch) in items.clone().zip(patches.chunks_exact_mut(count * 16)) {
            for (at, to) in window(w, item).zip(patch.chunks_exact_mut(w.channels)) {
                to.copy_from_slice(at.map_or(&c.outside, |at| &input[at..at + w.channels]));
            }
        }
        (&patches[..], count * 16)
    };
    let pixels = items.len();
    let mut sums = Vec::with_capacity(pixels * c.scales.len());
    for weights in c.weights.chunks_exact(count * 4) {
        sums.extend((0..pixels).map(|n| four_sums(runs(input, n * step, count), weights)));
    }
    for (n, output) in output[items.start * outs..items.end * outs].chunks_exact_mut(outs).enumerate() {
        finish(c, &sums, n, pixels, output);
    }
}

pub fn dense(c: &Conv, input: &[u8], output: &mut [u8], items: Range<usize>) {
    let count = c.window.channels.div_ceil(16);
    for group in items {
        let s = &c.scales[group];
        let sums = four_sums(runs(input, 0, count), &c.weights[group * count * 4..][..count * 4]);
        let sums = numbers(lanes::add(sums, four(&s.bias)));
        for (i, y) in output[group * 4..][..4].iter_mut().enumerate() {
            *y = times_once(sums[i], s.by[i], s.pow[i]).saturating_add(c.zero).clamp(-128, 127) as u8;
        }
    }
}

/// Products of the input with the weights of four outputs, added up for each output.
#[inline(always)]
pub fn four_sums(x: Runs, weights: Runs) -> Four {
    let mut s = [all(0); 4];
    for (x, w) in x.iter().zip(weights.as_chunks::<4>().0) {
        let x = sixteen(x);
        s[0] = add_products(s[0], x, sixteen(&w[0]));
        s[1] = add_products(s[1], x, sixteen(&w[1]));
        s[2] = add_products(s[2], x, sixteen(&w[2]));
        s[3] = add_products(s[3], x, sixteen(&w[3]));
    }
    totals(s)
}

pub fn depthwise(c: &Conv, input: &[u8], output: &mut [u8], items: Range<usize>) {
    let channels = c.window.channels;
    let taps = c.window.size[0] * c.window.size[1];
    let nothing = sixteen(&[0; 16]);
    let mut pixels: Vec<Runs> = Vec::with_capacity(taps);
    let mut sums = Vec::with_capacity(channels / 4);
    for item in items {
        pixels.clear();
        pixels.extend(window(&c.window, item).map(|at| at.map_or(&c.outside[..], |at| &input[at..at + channels]).as_chunks().0));
        sums.clear();
        for (run, weights) in c.weights.chunks_exact(taps).enumerate() {
            let mut s = [all(0); 4];
            let ((pairs, last), (weight_pairs, last_weight)) = (pixels.as_chunks::<2>(), weights.as_chunks::<2>());
            for ([x, y], [w, v]) in pairs.iter().zip(weight_pairs) {
                add_each(&mut s, [sixteen(&x[run]), sixteen(w), sixteen(&y[run]), sixteen(v)]);
            }
            for (x, w) in last.iter().zip(last_weight) {
                add_each(&mut s, [sixteen(&x[run]), sixteen(w), nothing, nothing]);
            }
            sums.extend(s);
        }
        finish(c, &sums, 0, 1, &mut output[item * channels..(item + 1) * channels]);
    }
}

pub fn add(t: &Add, a: &[u8], b: &[u8], output: &mut [u8], items: Range<usize>) {
    let range = items.start * ROW..items.end * ROW;
    let (by, pow, zero) = (all(t.by), all(t.pow), all(t.zero));
    let fours = a[range.clone()].as_chunks::<4>().0.iter().zip(b[range.clone()].as_chunks::<4>().0);
    for ((a, b), output) in fours.zip(output[range].as_chunks_mut::<4>().0) {
        let sums = std::array::from_fn(|i| t.a[usize::from(a[i])].wrapping_add(t.b[usize::from(b[i])]));
        *output = lanes::bytes(lanes::add(lanes::times(four(&sums), by, pow), zero));
    }
}

pub fn pool(w: &Window, input: &[u8], output: &mut [u8], items: Range<usize>) {
    for item in items {
        let places: Vec<usize> = window(w, item).flatten().collect();
        let count = places.len() as i32;
        for (c, y) in output[item * w.channels..(item + 1) * w.channels].iter_mut().enumerate() {
            let sum: i32 = places.iter().map(|at| i32::from(input[at + c] as i8)).sum();
            // Halves are rounded away from zero.
            *y = (if sum > 0 { (sum + count / 2) / count } else { (sum - count / 2) / count }) as u8;
        }
    }
}

/// Probabilities for scores whose steps stand for `scale`.
pub fn softmax(scale: f32, scores: &[u8]) -> Vec<f32> {
    let most = scores.iter().map(|s| *s as i8).max().unwrap_or(0);
    let mut out: Vec<f32> = scores.iter().map(|s| (f32::from(*s as i8) - f32::from(most)) * scale).map(f32::exp).collect();
    let sum: f32 = out.iter().sum();
    out.iter_mut().for_each(|p| *p /= sum);
    out
}
