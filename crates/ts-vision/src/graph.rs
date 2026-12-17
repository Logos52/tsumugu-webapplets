//! Turns the model file into a list of steps. Shapes, scales and weights are checked here, so
//! that running the steps cannot fail.

use crate::flat::{Res, Table, part, u16_at, u32_at};
use crate::kernel::{ROW, four_sums};
use crate::lanes::numbers;

const UNSUPPORTED: &str = "this model file needs an operation that is not supported";
const MISFIT: &str = "the model file is damaged: its parts do not fit together";

/// Most bytes one tensor may have. The largest one of the shipped model has 1.2 million.
const MOST: usize = 1 << 22;

/// The file as a list of steps.
pub struct Graph {
    pub steps: Vec<Step>,
    /// Bytes of each tensor. Tensors are named by their place in this list.
    pub sizes: Vec<usize>,
    /// The tensor that takes the photo: `side` by `side` pixels, three bytes each.
    pub input: usize,
    pub side: usize,
    /// For red, green and blue: the input byte for each of the 256 levels of the photo.
    pub levels: [[u8; 256]; 3],
    /// Number of probabilities that come out.
    pub classes: usize,
}

pub struct Step {
    pub work: Work,
    /// The tensors it reads. Only [`Work::Add`] uses the second one.
    pub from: [usize; 2],
    pub to: usize,
    /// The work can stop after each item: an output pixel, or [`ROW`] bytes of the output.
    pub items: usize,
    /// What one item costs, counted in multiplications.
    pub cost: usize,
    /// Tensors that no later step reads.
    pub drop: Vec<usize>,
}

pub enum Work {
    /// Replaces each byte by another one.
    Map(Box<[u8; 256]>),
    /// Each output channel is a weighted sum of all input channels in the window.
    Conv(Conv),
    /// Each output channel is a weighted sum of the same input channel in the window.
    Depthwise(Conv),
    /// Each output is a weighted sum of all inputs. An item is a group of four outputs.
    Dense(Conv),
    Add(Box<Add>),
    /// Means over the window.
    Pool(Window),
    /// Turns scores into probabilities. A step of the score stands for this much.
    Softmax(f32),
}

/// How a window moves over an image. Pairs are height and width.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub input: [usize; 2],
    pub channels: usize,
    pub output: [usize; 2],
    pub size: [usize; 2],
    pub stride: [usize; 2],
    /// Rows above and columns left of the image that the first window covers.
    pub before: [usize; 2],
}

pub struct Conv {
    pub window: Window,
    /// The weights in runs of sixteen, in the order in which the inner loops read them.
    ///
    /// In a depthwise convolution: for each sixteen channels, one run for each place in the window.
    /// Otherwise: for each group of four outputs and each sixteen input bytes, one run for each of
    /// the four. Zeros fill the last one.
    pub weights: Vec<[u8; 16]>,
    /// One entry for each group of four output channels.
    pub scales: Vec<Scale>,
    /// Zero point of the output.
    pub zero: i32,
    /// One pixel outside the image.
    pub outside: Vec<u8>,
}

/// How the sums of four output channels become bytes.
pub struct Scale {
    /// Added to the sums of products: the bias, and the part that comes from the zero point of
    /// the input, which is the same for every pixel.
    pub bias: [i32; 4],
    /// The factors for [`times`].
    pub by: [i32; 4],
    pub pow: [i32; 4],
}

pub struct Add {
    /// The scaled value for each input byte.
    pub a: [i32; 256],
    pub b: [i32; 256],
    pub by: i32,
    pub pow: i32,
    pub zero: i32,
}

// ---------------------------------------------------------------- scales

/// A scale as a number of 31 bits and a power of two, `by / 2^31 * 2^shift`, as TFLite splits it.
fn split(scale: f64) -> Res<(i32, i32)> {
    if !(scale.is_finite() && scale > 1e-30 && scale < 1e9) {
        return Err(MISFIT);
    }
    let bits = scale.to_bits();
    let mut shift = (bits >> 52) as i32 - 1022;
    let fraction = f64::from_bits((bits & ((1 << 52) - 1)) | (1022 << 52));
    let mut by = (fraction * f64::from(1u32 << 31)).round() as i64;
    if by == 1 << 31 {
        by /= 2;
        shift += 1;
    }
    Ok(if shift < -31 { (0, 0) } else { (by as i32, shift) })
}

/// The same for a scale below 1/2: the 31 bits and `2^(30 - right shift)`, which [`times`] takes.
fn split_small(scale: f64) -> Res<(i32, i32)> {
    let (by, shift) = split(scale)?;
    if (-30..0).contains(&shift) { Ok((by, 1 << (30 + shift))) } else { Err(UNSUPPORTED) }
}

/// Multiplies by `by / 2^31` and then by `pow / 2^30`, where `pow` is a power of two. TFLite's
/// reference code rounds both products: halves go up after the first one and away from zero after
/// the second.
#[inline(always)]
pub fn times(x: i32, by: i32, pow: i32) -> i32 {
    let x = ((i64::from(x) * i64::from(by) + (1 << 30)) >> 31) as i32;
    ((i64::from(x) * i64::from(pow) + (1 << 29) + i64::from(x >> 31)) >> 30) as i32
}

/// The same scale with one rounding, halves up. TFLite's reference code does this in a fully
/// connected layer.
pub fn times_once(x: i32, by: i32, pow: i32) -> i32 {
    let shift = 61 - pow.trailing_zeros();
    ((i64::from(x) * i64::from(by) + (1 << (shift - 1))) >> shift) as i32
}

// ---------------------------------------------------------------- tensors

const INT32: u8 = 2;
const UINT8: u8 = 3;
const INT8: u8 = 9;

struct Tensor {
    shape: Vec<usize>,
    kind: u8,
    /// Where the constant data is in the file. The length is 0 when the tensor is computed.
    data: (usize, usize),
    scales: Vec<f32>,
    /// Axis that `scales` belongs to when there are several.
    axis: i32,
    zero: i32,
}

impl Tensor {
    fn read(t: &Table, buffers: &[Table]) -> Res<Tensor> {
        let shape: Res<Vec<usize>> = t.list::<i32>(0)?.into_iter().map(|n| usize::try_from(n).map_err(|_| MISFIT)).collect();
        let shape = shape?;
        shape.iter().try_fold(1usize, |n, d| n.checked_mul(*d).filter(|n| (1..=MOST).contains(n))).ok_or(MISFIT)?;
        let kind = t.get(1, 0u8)?;
        let buffer = buffers.get(t.get(2, 0u32)? as usize).ok_or(MISFIT)?;
        let q = t.table(4)?;
        let (scales, zeros, axis) = match &q {
            Some(q) => (q.list::<f32>(2)?, q.list::<i64>(3)?, q.get(6, 0i32)?),
            None => (vec![], vec![], 0),
        };
        let zero = zeros.first().copied().unwrap_or(0);
        let fits = match kind {
            INT8 => (-128..=127).contains(&zero),
            UINT8 => (0..=255).contains(&zero),
            _ => zero == 0,
        };
        // Weights and biases have the zero point 0 in every channel.
        if !fits || (zeros.len() > 1 && zeros.iter().any(|z| *z != 0)) {
            return Err(MISFIT);
        }
        Ok(Tensor { shape, kind, data: buffer.blob(0)?, scales, axis, zero: zero as i32 })
    }
    fn len(&self) -> usize {
        self.shape.iter().product()
    }
    /// The one scale of a tensor of 8-bit numbers.
    fn scale(&self) -> Res<f64> {
        match self.scales.as_slice() {
            [s] if matches!(self.kind, INT8 | UINT8) => Ok(f64::from(*s)),
            _ => Err(UNSUPPORTED),
        }
    }
    /// Height, width and channels of one image.
    fn image(&self) -> Res<[usize; 3]> {
        match self.shape.as_slice() {
            [1, h, w, c] => Ok([*h, *w, *c]),
            // A row of numbers is an image of one pixel.
            [1, c] => Ok([1, 1, *c]),
            _ => Err(UNSUPPORTED),
        }
    }
    fn constant<'a>(&self, file: &'a [u8], kind: u8, size: usize) -> Res<&'a [u8]> {
        if self.kind != kind || self.data.1 != self.len() * size {
            return Err(MISFIT);
        }
        part(file, self.data.0, self.data.1)
    }
    /// Checks the activation that is built into an operator. The loops only limit their results to
    /// 8 bits, so the limits of the activation have to be those of the output bytes.
    fn check(&self, activation: u8) -> Res<()> {
        let six = (6.0 / self.scale()?).round() as i32;
        match activation {
            0 => Ok(()),
            // From 0 to 6.
            3 if self.zero == -128 && six >= 255 => Ok(()),
            _ => Err(UNSUPPORTED),
        }
    }
}

// ---------------------------------------------------------------- operators

const ADD: i32 = 0;
const AVERAGE_POOL: i32 = 1;
const CONV: i32 = 3;
const DEPTHWISE: i32 = 4;
const FULLY_CONNECTED: i32 = 9;
const RESHAPE: i32 = 22;
const SOFTMAX: i32 = 25;
const QUANTIZE: i32 = 114;

/// One operator of the file.
struct Op<'a> {
    code: i32,
    from: Vec<i32>,
    to: Vec<i32>,
    options: Option<Table<'a>>,
}

impl Op<'_> {
    fn option(&self, n: usize, or: i32) -> Res<i32> {
        self.options.as_ref().map_or(Ok(or), |t| t.get(n, or))
    }
    fn byte(&self, n: usize) -> Res<u8> {
        self.options.as_ref().map_or(Ok(0), |t| t.get(n, 0))
    }
    /// The window of an operator whose options start with the padding and the strides.
    fn window(&self, size: [usize; 2], from: &Tensor, to: &Tensor) -> Res<Window> {
        let ([ih, iw, channels], [oh, ow, _]) = (from.image()?, to.image()?);
        let stride = |n| usize::try_from(self.option(n, 1)?).ok().filter(|s| (1..=64).contains(s)).ok_or(UNSUPPORTED);
        let mut w = Window { input: [ih, iw], channels, output: [oh, ow], size, stride: [stride(2)?, stride(1)?], before: [0; 2] };
        let same = self.byte(0)? == 0;
        for d in 0..2 {
            let (input, size, stride) = (w.input[d], w.size[d], w.stride[d]);
            if size == 0 || size > 64 {
                return Err(UNSUPPORTED);
            }
            let count = if same { input.div_ceil(stride) } else { (input + 1).saturating_sub(size).div_ceil(stride) };
            if count != w.output[d] || count == 0 {
                return Err(MISFIT);
            }
            w.before[d] = if same { ((count - 1) * stride + size).saturating_sub(input) / 2 } else { 0 };
        }
        Ok(w)
    }
}

/// Reads the file and works out everything that does not depend on the photo.
pub fn read(file: &[u8]) -> Res<Graph> {
    let model = Table::root(file, b"TFL3")?;
    let buffers = model.tables(4)?;
    let parts = model.tables(2)?;
    let [main] = parts.as_slice() else { return Err(UNSUPPORTED) };
    let tensors: Vec<Tensor> = main.tables(0)?.iter().map(|t| Tensor::read(t, &buffers)).collect::<Res<_>>()?;
    let codes: Vec<i32> = model.tables(1)?.iter().map(|c| Ok(i32::from(c.get(0, 0i8)?).max(c.get(3, 0i32)?))).collect::<Res<_>>()?;
    let tensor = |n: Option<&i32>| -> Res<usize> { n.and_then(|n| usize::try_from(*n).ok()).filter(|n| *n < tensors.len()).ok_or(MISFIT) };

    let input = tensor(main.list::<i32>(1)?.first())?;
    let output = tensor(main.list::<i32>(2)?.first())?;
    let side = match tensors[input].image()? {
        [h, w, 3] if h == w && matches!(tensors[input].kind, INT8 | UINT8) => h,
        _ => return Err(UNSUPPORTED),
    };
    let levels = levels(&model, &buffers, file, &tensors[input])?;

    let mut steps: Vec<Step> = Vec::new();
    // A tensor that only has another shape than an earlier one stands for that one.
    let mut same: Vec<usize> = (0..tensors.len()).collect();
    let mut ready = vec![false; tensors.len()];
    ready[input] = true;
    // Where the probabilities are, and how many.
    let mut scores: Option<(usize, usize)> = None;
    for o in main.tables(3)? {
        let code = *codes.get(o.get(0, 0u32)? as usize).ok_or(MISFIT)?;
        let op = Op { code, from: o.list(1)?, to: o.list(2)?, options: o.table(4)? };
        let (from, to) = (tensor(op.from.first())?, tensor(op.to.first())?);
        let (a, out) = (&tensors[from], &tensors[to]);
        if scores.is_some_and(|(s, _)| s == same[from]) {
            // The file turns its probabilities into bytes of another type. They stay as they are here.
            if op.code != QUANTIZE {
                return Err(UNSUPPORTED);
            }
            same[to] = same[from];
            continue;
        }
        if !ready[same[from]] || ready[same[to]] || out.data.1 != 0 {
            return Err(MISFIT);
        }
        let mut second = same[from];
        let (work, items, cost) = match op.code {
            QUANTIZE => map(a, out)?,
            CONV | FULLY_CONNECTED | DEPTHWISE => {
                let (w, b) = (tensor(op.from.get(1))?, tensor(op.from.get(2))?);
                conv(file, &op, a, &tensors[w], &tensors[b], out)?
            }
            ADD => {
                let b = tensor(op.from.get(1))?;
                second = same[b];
                if !ready[second] {
                    return Err(MISFIT);
                }
                add(&op, a, &tensors[b], out)?
            }
            AVERAGE_POOL => pool(&op, a, out)?,
            SOFTMAX => {
                let beta = op.options.as_ref().map_or(Ok(0.0), |t| t.get(0, 0f32))?;
                if a.image()?[..2] != [1, 1] || a.len() != out.len() || a.kind != INT8 {
                    return Err(UNSUPPORTED);
                }
                scores = Some((to, a.len()));
                (Work::Softmax(beta * a.scale()? as f32), 1, 60 * a.len())
            }
            RESHAPE if a.len() == out.len() => {
                same[to] = same[from];
                continue;
            }
            _ => return Err(UNSUPPORTED),
        };
        ready[to] = true;
        steps.push(Step { work, from: [same[from], second], to, items, cost, drop: vec![] });
    }
    let classes = scores.filter(|(s, _)| *s == same[output]).ok_or(UNSUPPORTED)?.1;
    let mut seen = vec![false; tensors.len()];
    for s in steps.iter_mut().rev() {
        for t in s.from {
            if !std::mem::replace(&mut seen[t], true) {
                s.drop.push(t);
            }
        }
    }
    Ok(Graph { steps, sizes: tensors.iter().map(Tensor::len).collect(), input, side, levels, classes })
}

type Made = (Work, usize, usize);

/// Changes the scale or the type of each byte.
fn map(a: &Tensor, out: &Tensor) -> Res<Made> {
    if a.len() != out.len() {
        return Err(MISFIT);
    }
    let (by, shift) = split(a.scale()? / out.scale()?)?;
    if !(-30..=8).contains(&shift) {
        return Err(UNSUPPORTED);
    }
    let table = std::array::from_fn(|n| {
        let x = value(n as u8, a.kind) - a.zero;
        let y = times(x << shift.max(0), by, 1 << (30 + shift.min(0))).saturating_add(out.zero);
        if out.kind == INT8 { y.clamp(-128, 127) as u8 } else { y.clamp(0, 255) as u8 }
    });
    Ok((Work::Map(Box::new(table)), a.len().div_ceil(ROW), ROW * 4))
}

/// The number a byte stands for in a tensor of this type.
fn value(byte: u8, kind: u8) -> i32 {
    if kind == INT8 { i32::from(byte as i8) } else { i32::from(byte) }
}

/// A convolution of any kind. A fully connected layer is one on an image of one pixel.
fn conv(file: &[u8], op: &Op, a: &Tensor, weights: &Tensor, bias: &Tensor, out: &Tensor) -> Res<Made> {
    let depthwise = op.code == DEPTHWISE;
    let ([h, w, channels], [_, _, outs]) = (a.image()?, out.image()?);
    let (size, depth, activation) = match (op.code, weights.shape.as_slice()) {
        (CONV, [o, h, w, c]) if *o == outs => ([*h, *w], *c, op.byte(3)?),
        (DEPTHWISE, [1, h, w, o]) if *o == outs => ([*h, *w], *o, op.byte(4)?),
        (FULLY_CONNECTED, [o, c]) if *o == outs && h * w == 1 => ([1, 1], *c, op.byte(0)?),
        _ => return Err(UNSUPPORTED),
    };
    let window = if op.code == FULLY_CONNECTED {
        Window { input: [1; 2], channels, output: [1; 2], size, stride: [1; 2], before: [0; 2] }
    } else {
        // The spread of the window is after the activation, and for a depthwise convolution after
        // the number of outputs for each input too. Only 1 is supported for all of them.
        let first = if depthwise { 5 } else { 4 };
        if op.option(first, 1)? != 1 || op.option(first + 1, 1)? != 1 || (depthwise && op.option(3, 1)? != 1) {
            return Err(UNSUPPORTED);
        }
        op.window(size, a, out)?
    };
    let per_output = weights.scales.len() == outs && weights.axis == if depthwise { 3 } else { 0 };
    // The inner loops take 4 outputs at a time, or 16 channels of a depthwise convolution.
    if outs % if depthwise { 16 } else { 4 } != 0 || !(per_output || weights.scales.len() == 1) {
        return Err(UNSUPPORTED);
    }
    if [a.kind, out.kind] != [INT8; 2] || depth != channels || bias.shape != [outs] {
        return Err(MISFIT);
    }
    out.check(activation)?;

    let taps = size[0] * size[1];
    let count = if depthwise { taps } else { (taps * depth).div_ceil(16) };
    let runs = pack(weights.constant(file, INT8, 1)?, outs, count, depthwise);
    let zeros = vec![[a.zero as u8; 16]; count];
    let (from, to) = (a.scale()?, out.scale()?);
    let mut scales = vec![];
    for (group, bias) in bias.constant(file, INT32, 4)?.as_chunks::<4>().0.as_chunks::<4>().0.iter().enumerate() {
        // What an input of nothing but zero points adds to the sums.
        let extra = if depthwise {
            let runs = &runs[group / 4 * taps..][..taps];
            std::array::from_fn(|i| a.zero * runs.iter().map(|r| i32::from(r[group % 4 * 4 + i] as i8)).sum::<i32>())
        } else {
            numbers(four_sums(&zeros, &runs[group * 4 * count..][..4 * count]))
        };
        let mut s = Scale { bias: [0; 4], by: [0; 4], pow: [0; 4] };
        for i in 0..4 {
            let scale = weights.scales[if per_output { group * 4 + i } else { 0 }];
            (s.by[i], s.pow[i]) = split_small(from * f64::from(scale) / to)?;
            s.bias[i] = i32::from_le_bytes(bias[i]).wrapping_sub(extra[i]);
        }
        scales.push(s);
    }
    let items = window.output[0] * window.output[1];
    let conv = Conv { window, weights: runs, scales, zero: out.zero, outside: vec![a.zero as u8; channels] };
    // Besides the multiplications, each output is scaled and each depthwise sum is widened.
    let cost = count * 16 + 12;
    Ok(match op.code {
        DEPTHWISE => (Work::Depthwise(conv), items, outs * (2 * taps + 12)),
        CONV => (Work::Conv(conv), items, outs * cost),
        _ => (Work::Dense(conv), outs / 4, 4 * cost),
    })
}

/// The weights in the order of [`Conv::weights`], with `count` runs for each output, or for each
/// sixteen channels of a depthwise convolution.
fn pack(weights: &[u8], outs: usize, count: usize, depthwise: bool) -> Vec<[u8; 16]> {
    if depthwise {
        let (from, sixteens) = (weights.as_chunks().0, outs / 16);
        return (0..sixteens * count).map(|n| from[n % count * sixteens + n / count]).collect();
    }
    let mut to = vec![[0; 16]; outs * count];
    for (o, row) in weights.chunks_exact(weights.len() / outs).enumerate() {
        for (n, run) in row.chunks(16).enumerate() {
            to[(o / 4 * count + n) * 4 + o % 4][..run.len()].copy_from_slice(run);
        }
    }
    to
}

fn add(op: &Op, a: &Tensor, b: &Tensor, out: &Tensor) -> Res<Made> {
    if a.len() != out.len() || b.len() != out.len() || [a.kind, b.kind, out.kind] != [INT8; 3] {
        return Err(MISFIT);
    }
    // Both inputs are brought to one scale with 20 more bits, added, and scaled to the output.
    let (sa, sb) = (a.scale()?, b.scale()?);
    let twice = 2.0 * sa.max(sb);
    let table = |t: &Tensor, scale: f64| -> Res<[i32; 256]> {
        // This scale is at most 1/2.
        let (by, shift) = split(scale / twice)?;
        Ok(std::array::from_fn(|n| times((value(n as u8, INT8) - t.zero) << 20, by, 1 << (30 + shift.max(-30)))))
    };
    let (by, pow) = split_small(twice / (f64::from(1 << 20) * out.scale()?))?;
    out.check(op.byte(0)?)?;
    let add = Add { a: table(a, sa)?, b: table(b, sb)?, by, pow, zero: out.zero };
    Ok((Work::Add(Box::new(add)), out.len().div_ceil(ROW), ROW * 12))
}

fn pool(op: &Op, a: &Tensor, out: &Tensor) -> Res<Made> {
    let size = |n| usize::try_from(op.option(n, 0)?).map_err(|_| MISFIT);
    let window = op.window([size(4)?, size(3)?], a, out)?;
    let same_scale = a.scale()? == out.scale()? && a.zero == out.zero;
    if !same_scale || [a.kind, out.kind] != [INT8; 2] || out.image()?[2] != window.channels {
        return Err(UNSUPPORTED);
    }
    out.check(op.byte(5)?)?;
    let cost = window.channels.saturating_mul(window.size[0] * window.size[1] + 10);
    Ok((Work::Pool(window), window.output[0] * window.output[1], cost))
}

// ---------------------------------------------------------------- what the file says about itself

/// The table with the description that MediaPipe adds to a model file.
fn about<'a>(model: &Table, buffers: &[Table], file: &'a [u8]) -> Res<Option<Table<'a>>> {
    for m in model.tables(6)? {
        if m.text(0)? == b"TFLITE_METADATA" {
            let (at, len) = buffers.get(m.get(1, 0u32)? as usize).ok_or(MISFIT)?.blob(0)?;
            return Table::root(part(file, at, len)?, b"M001").map(Some);
        }
    }
    Ok(None)
}

/// For each colour and level of a photo, the byte of the input tensor. The description gives a
/// mean and a spread, and the tensor has a scale of its own.
fn levels(model: &Table, buffers: &[Table], file: &[u8], input: &Tensor) -> Res<[[u8; 256]; 3]> {
    const ABSENT: &str = "the model file does not say how to prepare a photo";
    let about = about(model, buffers, file)?.ok_or(ABSENT)?;
    let graphs = about.tables(3)?;
    let inputs = graphs.first().ok_or(ABSENT)?.tables(2)?;
    let mut found = None;
    for unit in inputs.first().ok_or(ABSENT)?.tables(4)? {
        // Kind 1 is normalisation.
        if unit.get(0, 0u8)? == 1 {
            found = unit.table(1)?;
        }
    }
    let found = found.ok_or(ABSENT)?;
    let (mean, spread) = (found.list::<f32>(0)?, found.list::<f32>(1)?);
    let scale = input.scale()?;
    let mut out = [[0; 256]; 3];
    for (c, levels) in out.iter_mut().enumerate() {
        let pick = |v: &[f32]| v.get(c).or(v.first()).copied().map(f64::from).ok_or(ABSENT);
        let (mean, spread) = (pick(&mean)?, pick(&spread)?);
        if !(mean.is_finite() && spread.is_finite() && spread > 0.0) {
            return Err(MISFIT);
        }
        for (p, v) in (0u8..).zip(levels) {
            let y = ((f64::from(p) - mean) / spread / scale).round() as i32;
            let y = y.saturating_add(input.zero);
            *v = if input.kind == INT8 { y.clamp(-128, 127) as u8 } else { y.clamp(0, 255) as u8 };
        }
    }
    Ok(out)
}

/// The class names. They are a text file in a ZIP archive that follows the model, stored
/// without compression. Empty when there is none.
pub fn labels(file: &[u8]) -> Vec<String> {
    let read = || -> Res<Vec<String>> {
        // The archive ends with a record of 22 bytes that says where its list of files is.
        let end = file.len().checked_sub(22).ok_or(MISFIT)?;
        if part(file, end, 4)? != b"PK\x05\x06" {
            return Ok(vec![]);
        }
        let mut at = u32_at(file, end + 16)?;
        for _ in 0..u16_at(file, end + 10)? {
            if part(file, at, 4)? != b"PK\x01\x02" {
                return Err(MISFIT);
            }
            let (how, len, start) = (u16_at(file, at + 10)?, u32_at(file, at + 24)?, u32_at(file, at + 42)?);
            let name = part(file, at + 46, u16_at(file, at + 28)?)?;
            if how == 0 && name.ends_with(b".txt") {
                let skip = 30 + u16_at(file, start.saturating_add(26))? + u16_at(file, start.saturating_add(28))?;
                let text = part(file, start.saturating_add(skip), len)?;
                return Ok(String::from_utf8_lossy(text).lines().map(str::to_string).collect());
            }
            at += 46 + name.len() + u16_at(file, at + 30)? + u16_at(file, at + 32)?;
        }
        Ok(vec![])
    };
    read().unwrap_or_default()
}
