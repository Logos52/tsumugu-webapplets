use crate::pitch::Contour;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub prev: Option<u8>,
    pub next: Option<u8>,
}

impl Position {
    pub const ALONE: Position = Position { prev: None, next: None };
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub pts: Vec<[f32; 2]>,

    pub start: f32,

    pub end: f32,
    pub neutral: bool,
}

const STEPS: usize = 21;

const NEUTRAL_LEN: f32 = 0.5;

fn is_neutral(t: u8) -> bool {
    !(1..=4).contains(&t)
}

fn ease(x: f32) -> f32 {
    0.5 - 0.5 * (std::f32::consts::PI * x.clamp(0.0, 1.0)).cos()
}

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

const LEVEL_SPREAD: f32 = 1.0;

pub fn normalise(learner: &Contour) -> Vec<[f32; 2]> {
    let y: Vec<f32> = learner.pts.iter().map(|p| p[1]).collect();
    let (m, sd) = (mean(y.iter().copied()), spread(&y).max(LEVEL_SPREAD));
    learner.pts.iter().map(|p| [p[0], (3.0 + 1.25 * (p[1] - m) / sd).clamp(1.0, 5.0)]).collect()
}

pub fn normalise_to(learner: &Contour, model: &[Segment]) -> Vec<[f32; 2]> {
    fit(learner, model).map_or_else(
        || normalise(learner),
        |f| learner.pts.iter().map(|p| [p[0], (f.centre + f.gain * (p[1] - f.mid)).clamp(0.5, 5.5)]).collect(),
    )
}

const GRID: usize = 60;

fn model_at(model: &[Segment], x: f32) -> Option<(f32, usize)> {
    let i = model.iter().position(|s| x <= s.end).unwrap_or(model.len().checked_sub(1)?);
    Some((sample(&model[i].pts, x)?, i))
}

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

struct Fit {
    pairs: Vec<(f32, f32, f32, usize)>,

    off: f32,

    model_spread: f32,
    centre: f32,
    gain: f32,
    mid: f32,
}

const BAND: f32 = 0.12;

const SHIFT_COST: f32 = 3.0;

fn fit(learner: &Contour, model: &[Segment]) -> Option<Fit> {
    if learner.pts.len() < 3 || learner.pts.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let at = |i: usize| i as f32 / (GRID - 1) as f32;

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
    let gain = if msd > 0.3 { (msd / spread(&ly).max(1e-3)).clamp(0.25, 0.8) } else { 0.4 };
    let mut pairs = warp(&l, &m, mid, centre, gain)?;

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

fn warp(l: &[(f32, Option<f32>)], m: &[(f32, f32, usize)], mid: f32, centre: f32, gain: f32) -> Option<Pairs> {
    let w = m.len();
    let y = |i: usize| l[i].1.map(|y| centre + gain * (y - mid));
    let mut cost = vec![f32::INFINITY; l.len() * w];
    let mut from = vec![0u8; l.len() * w];
    for i in 0..l.len() {
        for j in 0..w {
            let dx = (l[i].0 - m[j].0).abs();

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

pub fn similarity(learner: &Contour, model: &[Segment]) -> f32 {
    fit(learner, model).map_or(0.0, |f| (-(f.off / f.model_spread.clamp(0.5, 1.0) / 0.7).powi(2)).exp())
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Level,
    Rise,
    Fall,
    Dip,
}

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

pub fn describe(learner: &Contour, model: &[Segment]) -> String {
    let Some(f) = fit(learner, model) else {
        return "There was not enough voice to compare. Say it again, a little longer.".into();
    };

    let mut worst: Option<(f32, String)> = None;
    for (i, s) in model.iter().enumerate() {
        let part: Vec<&(f32, f32, f32, usize)> = f.pairs.iter().filter(|p| p.3 == i).collect();
        let (Some(a), Some(b)) = (part.first(), part.last()) else {
            continue;
        };

        let trim = if model.len() > 1 { 0.12 * (b.0 - a.0) } else { 0.0 };
        let raw: Vec<f32> = learner.pts.iter().filter(|p| p[0] >= a.0 + trim && p[0] <= b.0 - trim).map(|p| p[1]).collect();
        if raw.len() < 3 || s.pts.is_empty() {
            continue;
        }
        let heard = shape(&raw, 1.5);
        let y: Vec<f32> = s.pts.iter().map(|p| p[1]).collect();
        let want = shape(&y, 1.2);
        let high = mean(y.iter().copied());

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
            _ if s.neutral => heard == Shape::Level || shape(&raw, 4.0) == Shape::Level,
            Shape::Rise => heard == Shape::Rise || (heard == Shape::Dip && early_dip(&raw)),

            Shape::Dip => heard == Shape::Dip || (heard == Shape::Rise && after_low && starts_low),
            Shape::Fall => heard == Shape::Fall && drop > 1.3,
            Shape::Level if low => heard == Shape::Level || (heard == Shape::Fall && drop < 2.0),
            Shape::Level => heard == Shape::Level,
        };
        let height = mean(part.iter().map(|p| p.1 - p.2));
        let share = (b.0 - a.0) / (s.end - s.start).max(1e-3);
        let does = match heard {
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

    fn learner(tones: &[u8], per: f32) -> Contour {
        let mut pts: Vec<[f32; 2]> = word(tones).iter().flat_map(|s| s.pts.clone()).collect();
        pts.iter_mut().enumerate().for_each(|(i, p)| p[1] = p[1] * per + 0.15 * (i as f32 * 1.7).sin());
        let mut y: Vec<f32> = pts.iter().map(|p| p[1]).collect();
        y.sort_by(f32::total_cmp);
        let m = y[y.len() / 2];
        pts.iter_mut().for_each(|p| p[1] -= m);
        Contour { pts, gaps: vec![], start: 0.0, seconds: 0.5, median_hz: 200.0, range: 0.0 }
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
        let w = word(&[1, 5]);
        assert!(w[1].neutral && !w[0].neutral);
        assert!((w[0].end - 2.0 / 3.0).abs() < 1e-6 && w[0].end == w[1].start && w[1].end == 1.0);
        assert_eq!(w[1].pts[0][0], w[1].start);
        assert_eq!(w[1].pts[0][1], 2.0);

        assert_eq!(ends(&word(&[3, 1])[0].pts), (2.0, 1.0));
        assert!(word(&[]).is_empty());
    }

    #[test]
    fn normalise_removes_the_speakers_range() {
        let (a, b) = (normalise(&learner(&[4], 1.0)), normalise(&learner(&[4], 3.5)));
        assert!(a.iter().zip(&b).all(|(p, q)| (p[1] - q[1]).abs() < 0.3));
        assert!(a[0][1] > 4.5 && a[a.len() - 1][1] < 1.5);

        assert!(normalise(&learner(&[1], 2.0)).iter().all(|p| (p[1] - 3.0).abs() < 0.4));
    }

    #[test]
    fn normalise_to_puts_the_curve_on_the_model() {
        let near = normalise_to(&learner(&[1], 2.0), &word(&[1]));
        assert!(near.iter().all(|p| (p[1] - 5.0).abs() < 0.3));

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

        let mut l = learner(&[2], 2.5);
        l.pts.iter_mut().filter(|p| p[0] < 0.3).for_each(|p| p[1] -= 2.0 * (p[0] / 0.3 * std::f32::consts::PI).sin());
        assert_eq!(describe(&l, &word(&[2])), "Your tone has the right shape.");
    }

    #[test]
    fn describe_weighs_the_size_of_a_fall() {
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
        let mut l = learner(&[4, 3], 2.5);
        let low = l.pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        l.pts.iter_mut().filter(|p| (0.5..0.72).contains(&p[0])).for_each(|p| p[1] = low);
        assert_eq!(describe(&l, &word(&[4, 3])), "Your tones have the right shapes.");
    }

    #[test]
    fn describe_notices_a_low_first_tone() {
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
