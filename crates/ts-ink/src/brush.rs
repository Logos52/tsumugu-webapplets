//! Outlines of pen and brush lines with changing width, and the kind of a stroke.

use serde::{Deserialize, Serialize};

use crate::Pt;
use crate::geom::{add, corners, cosine, cross, directions, distance, dot, end_hook, length, lerp, magnitude, resample, scale, sub, unit};

/// One recorded position of the pen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dab {
    pub p: Pt,
    /// Time in milliseconds from any fixed start.
    pub t: f64,
    /// Pressure from 0 to 1, as reported by the device.
    pub pressure: f32,
    /// True when the device is a pen that measures pressure.
    pub pen: bool,
}

/// How a ribbon looks. Lengths are in the same unit as the points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    /// Width at middle pressure.
    pub size: f32,
    /// 0 keeps the width constant; 1 lets it change from almost nothing to twice `size`.
    pub thinning: f32,
    /// 0 follows the points exactly; values up to 1 follow them more loosely.
    pub smoothing: f32,
    /// Length over which the line grows to its full width. 0 gives a round start.
    pub taper_start: f32,
    /// Length over which the line narrows to a point. 0 gives a round end.
    pub taper_end: f32,
}

impl Default for Style {
    fn default() -> Self {
        Style { size: 16.0, thinning: 0.5, smoothing: 0.5, taper_start: 0.0, taper_end: 0.0 }
    }
}

/// The speed, in line widths per millisecond, that gives the middle width.
const MIDDLE_SPEED: f32 = 0.04;
/// Pressure that changes less than this is a device that always reports the same number.
const STEADY: f32 = 0.02;

#[derive(Clone, Copy)]
struct Sample {
    p: Pt,
    /// 0 is thin and 1 is thick.
    weight: f32,
}

/// The closed outline of a line through the points. Fill it with the non-zero rule, because
/// the outline can cross itself at a sharp corner.
///
/// The width follows `pressure` when every point comes from a pen and the pressure varies.
/// Otherwise it follows speed: slow is thick and fast is thin. Without usable times the width
/// is constant. Points that are not finite are skipped. One point gives a disc. No points, or a
/// size that is not above 0, give an empty outline.
pub fn ribbon(dabs: &[Dab], style: &Style) -> Vec<Pt> {
    let size = style.size;
    if !size.is_finite() || size <= 0.0 {
        return Vec::new();
    }
    let dabs: Vec<Dab> = dabs.iter().filter(|d| d.p[0].is_finite() && d.p[1].is_finite()).copied().collect();
    let Some(first) = dabs.first() else {
        return Vec::new();
    };
    let smoothing = style.smoothing.clamp(0.0, 1.0);
    // The second limit keeps a hairline over a long way from becoming a very large outline.
    let way: f32 = dabs.windows(2).map(|w| distance(w[0].p, w[1].p)).sum();
    let spacing = (size * 0.15).max(way / 5000.0);
    let samples = samples(&dabs, size, smoothing);
    let samples = subdivide(&round_corners(&samples, spacing, |_| smoothing), spacing);
    let thinning = style.thinning.clamp(0.0, 1.0);
    let half = |weight: f32| {
        let wide = 1.0 - thinning + 2.0 * thinning * weight;
        size * wide.max(0.05) / 2.0
    };
    if samples.len() < 2 {
        let weight = samples.first().map_or(0.5, |s| s.weight);
        return disc(first.p, half(weight));
    }

    let total: f32 = samples.windows(2).map(|w| distance(w[0].p, w[1].p)).sum();
    // Tapers longer than the line would leave no full width anywhere.
    let (mut head, mut tail) = (style.taper_start.max(0.0), style.taper_end.max(0.0));
    if head + tail > total {
        let k = total / (head + tail);
        head *= k;
        tail *= k;
    }
    let mut walked = 0.0;
    let mut radii = Vec::with_capacity(samples.len());
    for (i, s) in samples.iter().enumerate() {
        if i > 0 {
            walked += distance(samples[i - 1].p, s.p);
        }
        let grow = |from_end: f32, taper: f32| {
            if taper > 0.0 {
                // A sine-like curve: the sides leave the point quickly and join the body smoothly.
                let t = (from_end / taper).clamp(0.0, 1.0);
                t * (2.0 - t)
            } else {
                1.0
            }
        };
        radii.push(half(s.weight) * grow(walked, head).min(grow(total - walked, tail)));
    }
    outline(&samples, &radii)
}

fn samples(dabs: &[Dab], size: f32, smoothing: f32) -> Vec<Sample> {
    let pressures = || dabs.iter().map(|d| d.pressure);
    let (low, high) = pressures().fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), p| (l.min(p), h.max(p)));
    let by_pressure = dabs.iter().all(|d| d.pen && d.pressure.is_finite()) && high - low > STEADY;

    // Points closer together than this have no useful direction.
    let step = (size * 0.08).max(1e-3);
    let mut out: Vec<Sample> = Vec::with_capacity(dabs.len());
    let follow = 1.0 - smoothing * 0.75;
    let mut last = dabs[0];
    let mut weight = if by_pressure { dabs[0].pressure.clamp(0.0, 1.0) } else { 0.5 };
    out.push(Sample { p: last.p, weight });
    let mut at = last.p;
    for (i, d) in dabs.iter().enumerate().skip(1) {
        let moved = distance(d.p, last.p);
        let is_end = i == dabs.len() - 1;
        if moved < step && !is_end {
            continue;
        }
        let dt = (d.t - last.t) as f32;
        let target = if by_pressure {
            d.pressure.clamp(0.0, 1.0)
        } else if dt > 0.0 && dt.is_finite() {
            1.0 / (1.0 + moved / size / dt / MIDDLE_SPEED)
        } else {
            0.5
        };
        // Real pressure is already smooth. Speed from single events is not.
        weight += (target - weight) * if by_pressure { 0.8 } else { 0.35 };
        // The last point is kept exactly, so that the line ends where the pen ended.
        let next = if is_end { d.p } else { lerp(at, d.p, follow) };
        if distance(next, at) >= step * 0.25 {
            at = next;
            out.push(Sample { p: at, weight });
        }
        last = *d;
    }
    if !by_pressure && out.len() > 1 {
        // The first point has no speed of its own.
        out[0].weight = out[1].weight;
    }
    out
}

/// Replaces corners with curves. `share` gives, for the cosine of the turn at a point, how much
/// of the neighbouring segments is curved: 0 keeps the corner and 1 curves them up to their
/// middle. The curve stays inside the corner, so it cannot overshoot.
fn round_corners(line: &[Sample], spacing: f32, share: impl Fn(f32) -> f32) -> Vec<Sample> {
    let mix = |a: Sample, b: Sample, t: f32| Sample { p: lerp(a.p, b.p, t), weight: a.weight + (b.weight - a.weight) * t };
    let mut out = Vec::with_capacity(line.len());
    out.extend(line.first().copied());
    for w in line.windows(3) {
        let (a, b) = (sub(w[1].p, w[0].p), sub(w[2].p, w[1].p));
        let part = 0.5 * share(cosine(a, b));
        let cut = part * (magnitude(a) + magnitude(b));
        if cut < spacing {
            out.push(w[1]);
            continue;
        }
        let (from, to) = (mix(w[1], w[0], part), mix(w[1], w[2], part));
        let n = (cut / spacing).ceil().clamp(2.0, 16.0);
        for i in 0..=n as usize {
            let t = i as f32 / n;
            out.push(mix(mix(from, w[1], t), mix(w[1], to, t), t));
        }
    }
    if line.len() > 1 {
        out.extend(line.last().copied());
    }
    out
}

/// Adds points so that no segment is longer than `spacing`. Tapers need several points to
/// look curved.
fn subdivide(line: &[Sample], spacing: f32) -> Vec<Sample> {
    let mut out = Vec::with_capacity(line.len());
    out.extend(line.first().copied());
    for w in line.windows(2) {
        let n = (distance(w[0].p, w[1].p) / spacing).ceil().clamp(1.0, 1000.0);
        for i in 1..=n as usize {
            let t = i as f32 / n;
            out.push(Sample { p: lerp(w[0].p, w[1].p, t), weight: w[0].weight + (w[1].weight - w[0].weight) * t });
        }
    }
    // Two equal points have no direction between them.
    out.dedup_by(|b, a| distance(a.p, b.p) <= spacing * 1e-3);
    out
}

fn disc(c: Pt, r: f32) -> Vec<Pt> {
    let start = [r, 0.0];
    (0..24).map(|i| add(c, turn(start, i as f32 / 24.0 * std::f32::consts::TAU))).collect()
}

fn turn(v: Pt, angle: f32) -> Pt {
    let (s, c) = angle.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

/// Points on the arc from `c + from` turned by `angle`, without the two ends.
fn arc(out: &mut Vec<Pt>, c: Pt, from: Pt, angle: f32) {
    let steps = (angle.abs() / 0.3).ceil() as usize;
    for i in 1..steps {
        out.push(add(c, turn(from, angle * i as f32 / steps as f32)));
    }
}

fn outline(samples: &[Sample], radii: &[f32]) -> Vec<Pt> {
    let end = samples.len() - 1;
    let dirs: Vec<Pt> = samples.windows(2).map(|w| unit(sub(w[1].p, w[0].p))).collect();
    let normal = |d: Pt| [-d[1], d[0]];
    let mut left: Vec<Pt> = Vec::with_capacity(samples.len() * 2);
    let mut right: Vec<Pt> = Vec::with_capacity(samples.len() * 2);
    for (i, (s, r)) in samples.iter().zip(radii).enumerate() {
        let before = dirs[i.saturating_sub(1)];
        let after = dirs[i.min(end - 1)];
        let (n0, n1) = (scale(normal(before), *r), scale(normal(after), *r));
        let angle = cross(before, after).atan2(dot(before, after));
        let room =
            distance(samples[i.saturating_sub(1)].p, s.p).min(samples.get(i + 1).map_or(f32::INFINITY, |next| distance(s.p, next.p)));
        if i == 0 || i == end || *r * angle.abs() < room * 0.8 {
            let n = scale(unit(add(n0, n1)), *r);
            left.push(add(s.p, n));
            right.push(sub(s.p, n));
            continue;
        }
        // The bend is tighter than the line is wide. The outer side becomes an arc. The inner
        // side goes through the middle of the line, so that no part of the outline runs
        // backwards; with the non-zero rule a backward part could leave a hole.
        left.push(add(s.p, n0));
        right.push(sub(s.p, n0));
        if angle > 0.0 {
            arc(&mut right, s.p, scale(n0, -1.0), angle);
            left.push(s.p);
        } else {
            arc(&mut left, s.p, n0, angle);
            right.push(s.p);
        }
        left.push(add(s.p, n1));
        right.push(sub(s.p, n1));
    }
    let half_turn = -std::f32::consts::PI;
    let cap = |out: &mut Vec<Pt>, i: usize, dir: Pt, side: f32| {
        if radii[i] > 0.0 {
            arc(out, samples[i].p, scale(normal(dir), radii[i] * side), half_turn);
        }
    };
    let mut out = left;
    cap(&mut out, end, dirs[end - 1], 1.0);
    out.extend(right.iter().rev());
    cap(&mut out, 0, dirs[0], -1.0);
    out
}

/// The basic kinds of stroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrokeKind {
    /// 點
    Dot,
    /// 橫
    Horizontal,
    /// 豎
    Vertical,
    /// 撇
    LeftFalling,
    /// 捺
    RightFalling,
    /// 提
    Rising,
    /// Any stroke that ends in 鉤.
    Hook,
    /// A stroke with a corner and no hook, such as 橫折 or 橫撇.
    Turn,
}

/// The kind of a stroke from its centre line in glyph coordinates.
///
/// Only the line is known, not its thickness, so a short 豎 or a short 捺 counts as a dot.
pub fn classify(median: &[Pt]) -> StrokeKind {
    let (line, turns) = corners(median);
    let total = length(&line);
    if line.len() < 2 || !total.is_finite() || total <= 0.0 {
        return StrokeKind::Dot;
    }
    if end_hook(median).is_some() && total > 250.0 {
        return StrokeKind::Hook;
    }
    let steps = directions(&line);
    // A brush often starts with a short press in another direction, which is not a corner.
    let mut from = 0;
    let mut press = 0.0;
    for step in &steps[..steps.len() - 1] {
        press += magnitude(*step);
        if press >= total.min(333.0) * 0.3 {
            break;
        }
        from += 1;
    }
    if turns.iter().skip(from).any(|t| *t >= 50.0) {
        return StrokeKind::Turn;
    }
    let v = sub(line[line.len() - 1], line[from]);
    let angle = v[1].atan2(v[0]).to_degrees();
    if (-20.0..20.0).contains(&angle) {
        StrokeKind::Horizontal
    } else if (20.0..90.0).contains(&angle) {
        StrokeKind::Rising
    } else if total < 285.0 && (-125.0..-20.0).contains(&angle) {
        StrokeKind::Dot
    } else if (-72.0..-20.0).contains(&angle) {
        StrokeKind::RightFalling
    } else if (-101.0..-72.0).contains(&angle) {
        StrokeKind::Vertical
    } else {
        StrokeKind::LeftFalling
    }
}

/// Pressure along a stroke, as pairs of position (0 to 1) and pressure (0 to 1).
fn profile(kind: StrokeKind, corner: f32, lifts: bool) -> Vec<(f32, f32)> {
    let end = if lifts { 0.05 } else { 0.7 };
    match kind {
        StrokeKind::Dot => vec![(0.0, 0.15), (0.65, 1.0), (1.0, 0.6)],
        StrokeKind::Horizontal => vec![(0.0, 0.8), (0.15, 0.65), (0.5, 0.45), (0.85, 0.7), (1.0, 0.9)],
        StrokeKind::Vertical => vec![(0.0, 0.9), (0.15, 0.7), (0.5, 0.55), (0.85, 0.65), (1.0, 0.75)],
        StrokeKind::LeftFalling => vec![(0.0, 0.9), (0.3, 0.7), (0.7, 0.45), (1.0, 0.05)],
        StrokeKind::RightFalling => vec![(0.0, 0.2), (0.45, 0.5), (0.8, 1.0), (1.0, 0.05)],
        StrokeKind::Rising => vec![(0.0, 0.95), (0.3, 0.7), (1.0, 0.05)],
        StrokeKind::Hook => vec![(0.0, 0.8), (corner * 0.5, 0.5), (corner, 0.9), (1.0, 0.05)],
        StrokeKind::Turn => vec![(0.0, 0.8), (corner * 0.5, 0.5), (corner, 0.95), (corner + (1.0 - corner) * 0.4, 0.65), (1.0, end)],
    }
}

fn at(keys: &[(f32, f32)], s: f32) -> f32 {
    for w in keys.windows(2) {
        let ((a, p), (b, q)) = (w[0], w[1]);
        if s <= b {
            let t = if b > a { ((s - a) / (b - a)).clamp(0.0, 1.0) } else { 1.0 };
            return p + (q - p) * t * t * (3.0 - 2.0 * t);
        }
    }
    keys.last().map_or(0.5, |k| k.1)
}

/// Where the last sharp corner is, as a share of the length, and the direction after it.
fn last_corner(median: &[Pt]) -> Option<(f32, Pt)> {
    let (line, turns) = corners(median);
    let i = turns.iter().rposition(|t| *t >= 50.0)? + 1;
    let share = length(&line[..=i]) / length(&line);
    Some((share, sub(line[line.len() - 1], line[i])))
}

/// A model stroke as pen positions with the pressure of a brush: it presses, gets lighter, and
/// presses or lifts at the end as the kind of stroke asks. Times start at 0 and the pen moves
/// more slowly where it presses harder. The positions are in the coordinates of `median`.
pub fn model_dabs(median: &[Pt], kind: StrokeKind) -> Vec<Dab> {
    let total = length(median);
    if median.is_empty() || !total.is_finite() {
        return Vec::new();
    }
    let n = ((total / 12.0) as usize).clamp(12, 120);
    let corner = last_corner(median);
    let share = corner.map_or(0.8, |c| c.0.clamp(0.05, 0.95));
    let lifts = corner.is_some_and(|(_, after)| after[0] < 0.0);
    let keys = profile(kind, share, lifts);
    // Centre lines have few points. Gentle bends are made into curves, and sharp corners keep
    // most of their shape.
    let sparse: Vec<Sample> = median.iter().map(|p| Sample { p: *p, weight: 0.0 }).collect();
    let curved: Vec<Pt> = round_corners(&sparse, 4.0, |cos| if cos > 0.5 { 0.95 } else { 0.15 }).iter().map(|s| s.p).collect();
    let total = length(&curved);
    let mut t = 0.0;
    resample(&curved, n)
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let pressure = at(&keys, i as f32 / (n - 1) as f32);
            if i > 0 {
                // Units per millisecond.
                let speed = 1.6 - pressure;
                t += f64::from(total / (n - 1) as f32 / speed);
            }
            Dab { p, t, pressure, pen: true }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{bbox, in_polygon};

    fn line(step_ms: f64, pen: bool, pressure: impl Fn(usize) -> f32) -> Vec<Dab> {
        (0..=20).map(|i| Dab { p: [i as f32 * 10.0, 100.0], t: i as f64 * step_ms, pressure: pressure(i), pen }).collect()
    }

    /// Height of the outline at an x position, measured in small steps.
    fn width_at(shape: &[Pt], x: f32) -> f32 {
        (0..4000).filter(|i| in_polygon([x, *i as f32 * 0.05], shape)).count() as f32 * 0.05
    }

    fn style() -> Style {
        Style { size: 20.0, ..Style::default() }
    }

    #[test]
    fn slow_is_thicker_than_fast() {
        let slow = ribbon(&line(60.0, false, |_| 0.5), &style());
        let fast = ribbon(&line(4.0, false, |_| 0.5), &style());
        let (s, f) = (width_at(&slow, 150.0), width_at(&fast, 150.0));
        assert!(s > 22.0 && f < 18.0, "{s} {f}");
    }

    #[test]
    fn pen_pressure_sets_the_width_only_when_it_varies() {
        let rising = |i: usize| i as f32 / 20.0;
        let pen = ribbon(&line(10.0, true, rising), &style());
        assert!(width_at(&pen, 170.0) > width_at(&pen, 30.0) * 1.8);
        // A mouse reports pressure too, but it is not used.
        let mouse = ribbon(&line(10.0, false, rising), &style());
        let same = ribbon(&line(10.0, false, |_| 0.5), &style());
        assert_eq!(mouse, same);
        // A pen with constant pressure falls back to speed.
        assert_eq!(ribbon(&line(10.0, true, |_| 0.5), &style()), same);
    }

    #[test]
    fn no_thinning_and_no_times_give_constant_width() {
        let s = Style { thinning: 0.0, ..style() };
        let shape = ribbon(&line(3.0, false, |_| 0.5), &s);
        let still = ribbon(&line(0.0, false, |_| 0.5), &style());
        for x in [20.0, 100.0, 180.0] {
            assert!((width_at(&shape, x) - 20.0).abs() < 0.2);
            assert!((width_at(&still, x) - 20.0).abs() < 0.2);
        }
        // Round ends reach half a width past the line.
        let b = bbox(&shape).expect("points");
        assert!((b.min[0] + 10.0).abs() < 0.3 && (b.max[0] - 210.0).abs() < 0.3);
    }

    #[test]
    fn tapers_narrow_the_ends() {
        let s = Style { thinning: 0.0, taper_start: 60.0, taper_end: 60.0, ..style() };
        let shape = ribbon(&line(10.0, false, |_| 0.5), &s);
        assert!(width_at(&shape, 4.0) < 5.0 && width_at(&shape, 196.0) < 5.0);
        assert!(width_at(&shape, 100.0) > 19.0);
        let b = bbox(&shape).expect("points");
        assert!(b.min[0] >= -0.01 && b.max[0] <= 200.01);
    }

    #[test]
    fn few_or_bad_points() {
        let d = Dab { p: [50.0, 50.0], t: 0.0, pressure: 0.5, pen: false };
        assert!(ribbon(&[], &style()).is_empty());
        for dot in [ribbon(&[d], &style()), ribbon(&[d; 5], &style())] {
            let b = bbox(&dot).expect("a disc");
            assert!((b.width() - 20.0).abs() < 0.1 && (b.height() - 20.0).abs() < 0.2);
        }
        let bad = Dab { p: [f32::NAN, 0.0], ..d };
        assert!(ribbon(&[bad], &style()).is_empty());
        assert!(
            ribbon(&[d, bad, Dab { p: [90.0, 50.0], t: f64::NAN, ..d }], &style()).iter().all(|p| p[0].is_finite() && p[1].is_finite())
        );
    }

    #[test]
    fn a_sharp_corner_has_no_gap() {
        // 橫折: right, then down.
        let d: Vec<Dab> = [[0.0, 0.0], [50.0, 0.0], [100.0, 0.0], [100.0, 50.0], [100.0, 100.0]]
            .iter()
            .map(|p| Dab { p: *p, t: 0.0, pressure: 0.5, pen: false })
            .collect();
        let s = Style { smoothing: 0.0, size: 30.0, ..Style::default() };
        let shape = ribbon(&d, &s);
        for p in [[100.0, 0.0], [90.0, 10.0], [108.0, -8.0], [88.0, 12.0], [100.0, 12.0]] {
            assert!(in_polygon(p, &shape), "{p:?}");
        }
        assert!(!in_polygon([80.0, 20.0], &shape));
    }

    #[test]
    fn profiles_press_and_lift() {
        let pressure = |line: &[Pt], kind| -> Vec<f32> { model_dabs(line, kind).iter().map(|d| d.pressure).collect() };
        let heng = pressure(&[[100.0, 400.0], [900.0, 420.0]], StrokeKind::Horizontal);
        let (first, last) = (heng[0], heng[heng.len() - 1]);
        let middle = heng[heng.len() / 2];
        assert!(first > middle && last > middle);
        let pie = pressure(&[[700.0, 800.0], [200.0, 100.0]], StrokeKind::LeftFalling);
        assert!(pie[0] > 0.8 && pie[pie.len() - 1] < 0.1);
        let na = pressure(&[[300.0, 600.0], [900.0, 100.0]], StrokeKind::RightFalling);
        let most = na.iter().copied().fold(0.0, f32::max);
        let place = na.iter().position(|p| *p == most).expect("a largest value");
        assert!(place as f32 > na.len() as f32 * 0.7 && na[na.len() - 1] < 0.1);

        let dabs = model_dabs(&[[0.0, 0.0], [500.0, 0.0]], StrokeKind::Rising);
        assert_eq!(dabs[0].t, 0.0);
        assert!(dabs.windows(2).all(|w| w[1].t > w[0].t));
        assert!(model_dabs(&[], StrokeKind::Dot).is_empty());
    }
}
