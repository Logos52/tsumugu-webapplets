//! Model tone shapes on the five-level scale, and comparison of a learner's pitch with them.
//!
//! Level 5 is the top of a speaker's normal range and level 1 the bottom. Tones are numbered
//! 1 to 4. Every other number is taken as the neutral tone, usually written 5. The tones are
//! the tones as spoken: the caller applies tone sandhi first (你好 is 2 then 3).

use crate::pitch::Contour;
use serde::{Deserialize, Serialize};

/// The tones on each side of a syllable. Nothing on a side means the word ends there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub prev: Option<u8>,
    pub next: Option<u8>,
}

impl Position {
    /// A syllable said by itself.
    pub const ALONE: Position = Position { prev: None, next: None };
}

/// One syllable of a word model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    /// `x` is on the axis of the whole word, from `start` to `end`. `y` is the level, 1 to 5.
    pub pts: Vec<[f32; 2]>,
    /// Where the syllable starts in the word, 0 to 1.
    pub start: f32,
    /// Where the syllable ends in the word, 0 to 1.
    pub end: f32,
    pub neutral: bool,
}

/// Points in each model curve.
const STEPS: usize = 21;
/// Length of a neutral syllable beside a full one.
const NEUTRAL_LEN: f32 = 0.5;

fn is_neutral(t: u8) -> bool {
    !(1..=4).contains(&t)
}

/// Goes from 0 to 1 with a level start and end.
fn ease(x: f32) -> f32 {
    0.5 - 0.5 * (std::f32::consts::PI * x.clamp(0.0, 1.0)).cos()
}

/// Shape of one tone: `x` from 0 to 1, `y` from 1 to 5. Tone 1 is 55, tone 2 is 35, tone 4 is 51.
/// Tone 3 is 214 at the end of a word and 21 before another syllable. The neutral tone is level,
/// at a height set by the tone before it: 2 after tone 1, 3 after tone 2, 4 after tone 3, 1 after
/// tone 4. With no tone before it, or another neutral tone, it is at 3 or 2.
pub fn tone(t: u8, position: Position) -> Vec<[f32; 2]> {
    let y = |x: f32| match t {
        1 => 5.0,
        2 => 3.0 + 2.0 * x.powf(1.4),
        3 if position.next.is_some() => 1.0 + (1.0 - x).powf(1.5),
        3 if x < 0.45 => 2.0 - ease(x / 0.45),
        3 => 1.0 + 3.0 * ease((x - 0.45) / 0.55),
        4 => 5.0 - 4.0 * x.powf(1.2),
        _ => match position.prev {
            Some(1) => 2.0,
            Some(2) => 3.0,
            Some(3) => 4.0,
            Some(4) => 1.0,
            Some(_) => 2.0,
            None => 3.0,
        },
    };
    (0..STEPS)
        .map(|i| {
            let x = i as f32 / (STEPS - 1) as f32;
            [x, y(x)]
        })
        .collect()
}

/// Model of a whole word. A neutral syllable is half as long as a full one.
pub fn word(tones: &[u8]) -> Vec<Segment> {
    let len = |t: u8| if is_neutral(t) { NEUTRAL_LEN } else { 1.0 };
    let total: f32 = tones.iter().map(|t| len(*t)).sum();
    let mut at = 0.0;
    tones
        .iter()
        .enumerate()
        .map(|(i, &t)| {
            let start = at / total;
            at += len(t);
            let end = if i + 1 == tones.len() { 1.0 } else { at / total };
            let position = Position { prev: i.checked_sub(1).map(|p| tones[p]), next: tones.get(i + 1).copied() };
            let pts = tone(t, position).into_iter().map(|[x, y]| [start + x * (end - start), y]).collect();
            Segment { pts, start, end, neutral: is_neutral(t) }
        })
        .collect()
}

fn mean(v: impl Iterator<Item = f32>) -> f32 {
    let (s, n) = v.fold((0.0, 0), |(s, n), x| (s + x, n + 1));
    if n == 0 { 0.0 } else { s / n as f32 }
}

fn spread(v: &[f32]) -> f32 {
    let m = mean(v.iter().copied());
    mean(v.iter().map(|x| (x - m) * (x - m))).sqrt()
}

/// A curve whose pitch varies less than this (standard deviation, semitones) is treated as
/// level. Without the limit the small wobble of a level tone would be stretched over the scale.
const LEVEL_SPREAD: f32 = 1.0;

/// Puts a learner's curve on the five-level axis of the models. The curve is centred on level 3
/// and scaled by its own standard deviation, so speakers with a wide and a narrow range look
/// alike. The result stays within 1 to 5. A level curve comes out at level 3, because one curve
/// alone does not show how high it is in the speaker's range; [`normalise_to`] moves it beside a model.
pub fn normalise(learner: &Contour) -> Vec<[f32; 2]> {
    let y: Vec<f32> = learner.pts.iter().map(|p| p[1]).collect();
    let (m, sd) = (mean(y.iter().copied()), spread(&y).max(LEVEL_SPREAD));
    learner.pts.iter().map(|p| [p[0], (3.0 + 1.25 * (p[1] - m) / sd).clamp(1.0, 5.0)]).collect()
}

/// Puts a learner's curve on the same axis as `model`: same mean level and, when the model is not
/// level, same spread. Use it to draw both curves on one chart.
pub fn normalise_to(learner: &Contour, model: &[Segment]) -> Vec<[f32; 2]> {
    fit(learner, model).map_or_else(
        || normalise(learner),
        |f| learner.pts.iter().map(|p| [p[0], (f.centre + f.gain * (p[1] - f.mid)).clamp(0.5, 5.5)]).collect(),
    )
}

/// Points both curves are sampled at before they are compared.
const GRID: usize = 60;

fn model_at(model: &[Segment], x: f32) -> Option<(f32, usize)> {
    let i = model.iter().position(|s| x <= s.end).unwrap_or(model.len().checked_sub(1)?);
    Some((sample(&model[i].pts, x)?, i))
}

/// Straight-line value of a curve at `x`.
fn sample(pts: &[[f32; 2]], x: f32) -> Option<f32> {
    let (first, last) = (pts.first()?, pts.last()?);
    if x <= first[0] {
        return Some(first[1]);
    }
    for w in pts.windows(2) {
        if x <= w[1][0] {
            let d = w[1][0] - w[0][0];
            return Some(if d > 1e-9 { w[0][1] + (w[1][1] - w[0][1]) * (x - w[0][0]) / d } else { w[1][1] });
        }
    }
    Some(last[1])
}

/// A learner's curve laid along a model by time warping.
struct Fit {
    /// Matched points: learner's `x`, learner's level, model level, model syllable.
    pairs: Vec<(f32, f32, f32, usize)>,
    /// Root mean square difference between the curves, in levels.
    off: f32,
    /// Mean distance of the model from its own centre, in levels.
    model_spread: f32,
    centre: f32,
    gain: f32,
    mid: f32,
}

/// Largest shift in time, as a share of the word.
const BAND: f32 = 0.12;
/// Cost of a shift by the whole word, in levels. Without it the warping could squeeze a wrong
/// part of a curve until it no longer counts.
const SHIFT_COST: f32 = 3.0;

fn fit(learner: &Contour, model: &[Segment]) -> Option<Fit> {
    if learner.pts.len() < 3 || learner.pts.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let at = |i: usize| i as f32 / (GRID - 1) as f32;
    // Inside a gap there is no pitch. Those points keep their place in time and match any level.
    let l: Vec<(f32, Option<f32>)> = (0..GRID)
        .map(at)
        .map(|x| (x, if learner.gaps.iter().any(|g| x > g[0] && x < g[1]) { None } else { sample(&learner.pts, x) }))
        .collect();
    let m: Vec<(f32, f32, usize)> = (0..GRID).map(at).filter_map(|x| model_at(model, x).map(|(y, i)| (x, y, i))).collect();
    let ly: Vec<f32> = l.iter().filter_map(|p| p.1).collect();
    if ly.len() < 3 || m.is_empty() {
        return None;
    }
    let my: Vec<f32> = m.iter().map(|p| p.1).collect();
    let (mid, mut centre) = (mean(ly.iter().copied()), mean(my.iter().copied()));
    let msd = spread(&my);
    let gain = if msd > 0.3 {
        // Five levels take between 5 and 16 semitones in real speakers. Outside that the curve
        // has the wrong amount of movement, and stretching it would hide the mistake.
        (msd / spread(&ly).max(1e-3)).clamp(0.25, 0.8)
    } else {
        // A level model has no spread to match. A speaker's five levels cover about an octave.
        0.4
    };
    let mut pairs = warp(&l, &m, mid, centre, gain)?;
    // The first pass fixes the timing. The second uses it to place the learner's height.
    centre += mean(pairs.iter().map(|p| p.2 - p.1));
    pairs = warp(&l, &m, mid, centre, gain)?;
    let c = mean(my.iter().copied());
    Some(Fit {
        off: mean(pairs.iter().map(|p| (p.1 - p.2).powi(2))).sqrt(),
        model_spread: mean(my.iter().map(|y| (y - c).abs())),
        pairs,
        centre,
        gain,
        mid,
    })
}

type Pairs = Vec<(f32, f32, f32, usize)>;

/// Dynamic time warping of the learner's points on the model's points.
fn warp(l: &[(f32, Option<f32>)], m: &[(f32, f32, usize)], mid: f32, centre: f32, gain: f32) -> Option<Pairs> {
    let w = m.len();
    let y = |i: usize| l[i].1.map(|y| centre + gain * (y - mid));
    let mut cost = vec![f32::INFINITY; l.len() * w];
    let mut from = vec![0u8; l.len() * w];
    for i in 0..l.len() {
        for j in 0..w {
            let dx = (l[i].0 - m[j].0).abs();
            // The corners are always allowed: the ends of the curves belong together.
            if dx > BAND && !(i == 0 && j == 0) && !(i + 1 == l.len() && j + 1 == w) {
                continue;
            }
            let here = y(i).map_or(0.0, |y| (y - m[j].1).abs()) + SHIFT_COST * dx;
            let prev = [
                if i > 0 && j > 0 { cost[(i - 1) * w + j - 1] } else { f32::INFINITY },
                if i > 0 { cost[(i - 1) * w + j] } else { f32::INFINITY },
                if j > 0 { cost[i * w + j - 1] } else { f32::INFINITY },
            ];
            let k = (0..3).min_by(|a, b| prev[*a].total_cmp(&prev[*b])).unwrap_or(0);
            cost[i * w + j] = here + if i == 0 && j == 0 { 0.0 } else { prev[k] };
            from[i * w + j] = k as u8;
        }
    }
    if !cost[l.len() * w - 1].is_finite() {
        return None;
    }
    let (mut i, mut j) = (l.len() - 1, w - 1);
    let mut out = Vec::with_capacity(l.len() + w);
    loop {
        if let Some(y) = y(i) {
            out.push((l[i].0, y, m[j].1, m[j].2));
        }
        if i == 0 && j == 0 {
            break;
        }
        match from[i * w + j] {
            0 => (i, j) = (i - 1, j - 1),
            1 => i -= 1,
            _ => j -= 1,
        }
    }
    out.reverse();
    if out.is_empty() { None } else { Some(out) }
}

/// How well a learner's curve matches a model: 1 is the same shape, 0 is nothing alike. Timing may
/// differ a little, and the speaker's own pitch height and range do not matter. A curve with fewer
/// than three points gives 0.
///
/// A single level syllable scores well against tone 1 at any height, because one syllable does not
/// show where the speaker's range lies.
pub fn similarity(learner: &Contour, model: &[Segment]) -> f32 {
    // The error is weighed against the movement in the model: half a level matters more in
    // tone 2 than in tone 4.
    fit(learner, model).map_or(0.0, |f| (-(f.off / f.model_spread.clamp(0.5, 1.0) / 0.7).powi(2)).exp())
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Level,
    Rise,
    Fall,
    Dip,
}

/// Shape of a run of points, given the smallest change that counts.
fn shape(y: &[f32], least: f32) -> Shape {
    let n = y.len();
    let k = (n / 5).max(1);
    let (a, b) = (mean(y[..k].iter().copied()), mean(y[n - k..].iter().copied()));
    let low = y.iter().copied().fold(f32::INFINITY, f32::min);
    if a - low > least * 0.5 && b - low > least && b > a - least {
        Shape::Dip
    } else if b - a > least {
        Shape::Rise
    } else if a - b > least {
        Shape::Fall
    } else {
        Shape::Level
    }
}

/// True when a curve that goes down and then up is a second tone. Many speakers start the second
/// tone with a small early dip. In a third tone the low point comes later and lies deeper.
fn early_dip(y: &[f32]) -> bool {
    let (at, low) = y.iter().copied().enumerate().fold((0, f32::INFINITY), |m, p| if p.1 < m.1 { p } else { m });
    let (down, up) = (y[0] - low, y[y.len() - 1] - low);
    (at as f32) < 0.33 * y.len() as f32 && down < 0.35 * up
}

fn syllable_name(i: usize, count: usize) -> String {
    const NAMES: [&str; 6] = ["first", "second", "third", "fourth", "fifth", "sixth"];
    match NAMES.get(i) {
        _ if count == 1 => "Your syllable".into(),
        Some(n) => format!("Your {n} syllable"),
        None => format!("Your syllable number {}", i + 1),
    }
}

/// One plain line of advice about the syllable that is furthest from the model, for example
/// "Your second syllable rises; it should fall from high to low."
pub fn describe(learner: &Contour, model: &[Segment]) -> String {
    let Some(f) = fit(learner, model) else {
        return "There was not enough voice to compare. Say it again, a little longer.".into();
    };
    // (size of the error, advice)
    let mut worst: Option<(f32, String)> = None;
    for (i, s) in model.iter().enumerate() {
        let part: Vec<&(f32, f32, f32, usize)> = f.pairs.iter().filter(|p| p.3 == i).collect();
        let (Some(a), Some(b)) = (part.first(), part.last()) else {
            continue;
        };
        // The ends of a syllable are pulled towards its neighbours, so they are left out.
        let trim = if model.len() > 1 { 0.12 * (b.0 - a.0) } else { 0.0 };
        let raw: Vec<f32> = learner.pts.iter().filter(|p| p[0] >= a.0 + trim && p[0] <= b.0 - trim).map(|p| p[1]).collect();
        if raw.len() < 3 || s.pts.is_empty() {
            continue;
        }
        let heard = shape(&raw, 1.5);
        let y: Vec<f32> = s.pts.iter().map(|p| p[1]).collect();
        let want = shape(&y, 1.2);
        let high = mean(y.iter().copied());
        // Levels from the highest to the lowest point, on the scale that fits the whole word.
        let drop = f.gain * (raw.iter().copied().fold(f32::MIN, f32::max) - raw.iter().copied().fold(f32::MAX, f32::min));
        let after_low = i > 0 && model[i - 1].pts.last().is_some_and(|p| p[1] < 2.2);
        let starts_low = f.centre + f.gain * (mean(raw[..raw.len().div_ceil(4)].iter().copied()) - f.mid) < 2.0;
        let should = match want {
            _ if s.neutral => "be short and light, with no tone of its own",
            Shape::Rise => "rise from the middle to high",
            Shape::Fall => "fall from high to low",
            Shape::Dip => "go down low first and then rise",
            Shape::Level if high > 4.0 => "stay high and level",
            Shape::Level => "stay low and not rise",
        };
        let low = want == Shape::Level && high < 2.0;
        let fits = match want {
            // A neutral syllable is too short to have a shape worth judging; only a large movement counts.
            _ if s.neutral => heard == Shape::Level || shape(&raw, 4.0) == Shape::Level,
            Shape::Rise => heard == Shape::Rise || (heard == Shape::Dip && early_dip(&raw)),
            // After a low ending the voice is already down, so only the rise is left to hear.
            Shape::Dip => heard == Shape::Dip || (heard == Shape::Rise && after_low && starts_low),
            Shape::Fall => heard == Shape::Fall && drop > 1.3,
            Shape::Level if low => heard == Shape::Level || (heard == Shape::Fall && drop < 2.0),
            Shape::Level => heard == Shape::Level,
        };
        let height = mean(part.iter().map(|p| p.1 - p.2));
        let share = (b.0 - a.0) / (s.end - s.start).max(1e-3);
        let does = match heard {
            // The direction is right, so the advice has to name the size of the movement.
            Shape::Fall if want == Shape::Fall => "falls only a little",
            Shape::Fall if low => "falls from too high",
            Shape::Level => "stays level",
            Shape::Rise => "rises",
            Shape::Fall => "falls",
            Shape::Dip => "goes down and then up",
        };
        let name = syllable_name(i, model.len());
        let size = mean(part.iter().map(|p| (p.1 - p.2).abs()));
        let advice = if !fits {
            Some((10.0 + size, format!("{name} {does}; it should {should}.")))
        } else if model.len() > 1 && height.abs() > 0.8 {
            Some((size, format!("{name} is too {}; it should {should}.", if height > 0.0 { "high" } else { "low" })))
        } else if s.neutral && share > 1.6 {
            Some((size, format!("{name} is too long; it should {should}.")))
        } else {
            None
        };
        if let Some(a) = advice
            && worst.as_ref().is_none_or(|w| a.0 > w.0)
        {
            worst = Some(a);
        }
    }
    match worst {
        Some((_, text)) => text,
        None if model.len() > 1 => "Your tones have the right shapes.".into(),
        None => "Your tone has the right shape.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ends(v: &[[f32; 2]]) -> (f32, f32) {
        (v[0][1], v[v.len() - 1][1])
    }

    /// A learner who follows `tones` with `per` semitones for each level, plus a small wobble.
    fn learner(tones: &[u8], per: f32) -> Contour {
        let mut pts: Vec<[f32; 2]> = word(tones).iter().flat_map(|s| s.pts.clone()).collect();
        pts.iter_mut().enumerate().for_each(|(i, p)| p[1] = p[1] * per + 0.15 * (i as f32 * 1.7).sin());
        let mut y: Vec<f32> = pts.iter().map(|p| p[1]).collect();
        y.sort_by(f32::total_cmp);
        let m = y[y.len() / 2];
        pts.iter_mut().for_each(|p| p[1] -= m);
        Contour { pts, gaps: vec![], seconds: 0.5, median_hz: 200.0, range: 0.0 }
    }

    #[test]
    fn tones_follow_the_five_level_scale() {
        let p = Position::ALONE;
        assert_eq!(ends(&tone(1, p)), (5.0, 5.0));
        assert_eq!(ends(&tone(2, p)), (3.0, 5.0));
        assert_eq!(ends(&tone(4, p)), (5.0, 1.0));
        let t3 = tone(3, p);
        assert_eq!(ends(&t3), (2.0, 4.0));
        let low = t3.iter().map(|p| p[1]).fold(9.0, f32::min);
        assert!((low - 1.0).abs() < 0.05);
        assert_eq!(ends(&tone(3, Position { prev: None, next: Some(1) })), (2.0, 1.0));
    }

    #[test]
    fn neutral_height_comes_from_the_tone_before() {
        for (prev, level) in [(1, 2.0), (2, 3.0), (3, 4.0), (4, 1.0)] {
            assert_eq!(ends(&tone(5, Position { prev: Some(prev), next: None })), (level, level));
        }
    }

    #[test]
    fn word_places_syllables_in_order() {
        // 桌子: tone 1 and neutral.
        let w = word(&[1, 5]);
        assert!(w[1].neutral && !w[0].neutral);
        assert!((w[0].end - 2.0 / 3.0).abs() < 1e-6 && w[0].end == w[1].start && w[1].end == 1.0);
        assert_eq!(w[1].pts[0][0], w[1].start);
        assert_eq!(w[1].pts[0][1], 2.0);
        // 老師: the third tone stays low before another syllable.
        assert_eq!(ends(&word(&[3, 1])[0].pts), (2.0, 1.0));
        assert!(word(&[]).is_empty());
    }

    #[test]
    fn normalise_removes_the_speakers_range() {
        let (a, b) = (normalise(&learner(&[4], 1.0)), normalise(&learner(&[4], 3.5)));
        assert!(a.iter().zip(&b).all(|(p, q)| (p[1] - q[1]).abs() < 0.3));
        assert!(a[0][1] > 4.5 && a[a.len() - 1][1] < 1.5);
        // A level tone stays level.
        assert!(normalise(&learner(&[1], 2.0)).iter().all(|p| (p[1] - 3.0).abs() < 0.4));
    }

    #[test]
    fn normalise_to_puts_the_curve_on_the_model() {
        let near = normalise_to(&learner(&[1], 2.0), &word(&[1]));
        assert!(near.iter().all(|p| (p[1] - 5.0).abs() < 0.3));
        // Too little voice still gives something to draw.
        let two = Contour { pts: vec![[0.0, 0.0], [1.0, 0.0]], ..Contour::default() };
        assert_eq!(normalise_to(&two, &word(&[1])).len(), 2);
    }

    #[test]
    fn similarity_prefers_the_right_tones() {
        let words: Vec<Vec<u8>> = (1..=4).map(|a| vec![a]).chain((1..=4).flat_map(|a| (1..=5).map(move |b| vec![a, b]))).collect();
        for per in [1.5, 2.5, 3.5] {
            for w in &words {
                let l = learner(w, per);
                let own = similarity(&l, &word(w));
                assert!(own > 0.85, "{w:?} {per} {own}");
                for other in words.iter().filter(|o| o.len() == w.len() && *o != w) {
                    let s = similarity(&l, &word(other));
                    assert!(s < own - 0.1, "{w:?} said, {other:?} asked: {s} against {own}");
                }
            }
        }
    }

    #[test]
    fn similarity_is_low_for_another_single_tone() {
        for a in 1..=4u8 {
            for b in (1..=4u8).filter(|b| *b != a) {
                let s = similarity(&learner(&[a], 2.5), &word(&[b]));
                assert!(s < 0.6, "{a} said, {b} asked: {s}");
            }
        }
    }

    #[test]
    fn similarity_allows_different_timing() {
        let mut l = learner(&[2, 4], 2.5);
        l.pts.iter_mut().for_each(|p| p[0] = p[0].powf(1.15));
        assert!(similarity(&l, &word(&[2, 4])) > 0.8);
    }

    #[test]
    fn similarity_handles_odd_input() {
        assert_eq!(similarity(&Contour::default(), &word(&[1])), 0.0);
        assert_eq!(similarity(&learner(&[1], 2.0), &[]), 0.0);
        let mut l = learner(&[1], 2.0);
        l.pts[3][1] = f32::NAN;
        assert_eq!(similarity(&l, &word(&[1])), 0.0);
    }

    #[test]
    fn describe_names_the_syllable_and_the_fix() {
        let d = |said: &[u8], asked: &[u8]| describe(&learner(said, 2.5), &word(asked));
        // 學校 said with a rising second syllable.
        assert_eq!(d(&[2, 2], &[2, 4]), "Your second syllable rises; it should fall from high to low.");
        assert_eq!(d(&[4], &[1]), "Your syllable falls; it should stay high and level.");
        assert_eq!(d(&[1], &[2]), "Your syllable stays level; it should rise from the middle to high.");
        assert_eq!(d(&[2], &[3]), "Your syllable rises; it should go down low first and then rise.");
        assert_eq!(d(&[2, 1], &[3, 1]), "Your first syllable rises; it should stay low and not rise.");
        assert!(describe(&Contour::default(), &word(&[1])).contains("not enough voice"));
    }

    #[test]
    fn describe_accepts_every_correct_word() {
        for a in 1..=4 {
            assert_eq!(describe(&learner(&[a], 2.0), &word(&[a])), "Your tone has the right shape.", "{a}");
            for b in 1..=5 {
                assert_eq!(describe(&learner(&[a, b], 2.0), &word(&[a, b])), "Your tones have the right shapes.", "{a} {b}");
            }
        }
    }

    #[test]
    fn describe_tells_the_second_tone_from_the_third() {
        assert_eq!(
            describe(&learner(&[3], 2.5), &word(&[2])),
            "Your syllable goes down and then up; it should rise from the middle to high."
        );
        // A second tone with the small early dip that many speakers have.
        let mut l = learner(&[2], 2.5);
        l.pts.iter_mut().filter(|p| p[0] < 0.3).for_each(|p| p[1] -= 2.0 * (p[0] / 0.3 * std::f32::consts::PI).sin());
        assert_eq!(describe(&l, &word(&[2])), "Your tone has the right shape.");
    }

    #[test]
    fn describe_weighs_the_size_of_a_fall() {
        // 大家 (4 1) with a low first syllable, and 老師 (3 1) with a high fall.
        assert_eq!(
            describe(&learner(&[3, 1], 2.5), &word(&[4, 1])),
            "Your first syllable falls only a little; it should fall from high to low."
        );
        assert_eq!(
            describe(&learner(&[4, 1], 2.5), &word(&[3, 1])),
            "Your first syllable falls from too high; it should stay low and not rise."
        );
    }

    #[test]
    fn describe_accepts_a_third_tone_that_starts_at_the_bottom() {
        // 漢語 (4 3): the voice is already low when the second syllable starts.
        let mut l = learner(&[4, 3], 2.5);
        let low = l.pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        l.pts.iter_mut().filter(|p| (0.5..0.72).contains(&p[0])).for_each(|p| p[1] = low);
        assert_eq!(describe(&l, &word(&[4, 3])), "Your tones have the right shapes.");
    }

    #[test]
    fn describe_notices_a_low_first_tone() {
        // 今天 (1 1) with the second syllable at the bottom of the range.
        let mut l = learner(&[1, 1], 2.5);
        l.pts.iter_mut().filter(|p| p[0] > 0.5).for_each(|p| p[1] -= 8.0);
        let text = describe(&l, &word(&[1, 1]));
        assert!(text.contains("second syllable is too low") || text.contains("first syllable is too high"), "{text}");
    }

    #[test]
    fn types_survive_json() {
        let w = word(&[3, 5]);
        let back: Vec<Segment> = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
        assert_eq!(back.len(), 2);
        assert!(back[1].neutral);
    }
}
