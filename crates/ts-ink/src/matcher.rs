//! Compares strokes drawn by a learner with the strokes of a character.
//!
//! The tests for distance, end points, direction, length and shape, and the thresholds marked
//! below, come from Hanzi Writer (`src/strokeMatches.ts`), Copyright (c) 2014 David Chanin,
//! used under the MIT License. The full notice is at the top of `geom.rs`.
//!
//! Differences from Hanzi Writer: distance is measured between points at the same share of the
//! two lines, not to the nearest place on the model, so it also sees direction; very short
//! strokes are compared by the line between their ends; a missing or added hook is a wrong
//! shape, and so is a line that bows much more than the model or lacks its corner; a stroke has a largest length; and a later stroke that fits better is reported.

use serde::{Deserialize, Serialize};
use ts_packs::StrokeData;

use crate::Pt;
use crate::brush::{StrokeKind, classify};
use crate::geom::{
    add, cosine, cross, distance, dot, end_hook, frechet, length, magnitude, normalize, resample, scale, simplify, sub, unit,
};

/// Mean distance allowed for the first stroke, when nothing on the canvas shows where it goes
/// (Hanzi Writer).
const FIRST_DISTANCE: f32 = 350.0;
/// Mean distance allowed for the other strokes (Hanzi Writer: half of the first).
const NEXT_DISTANCE: f32 = 175.0;
/// Distance allowed at each end (Hanzi Writer).
const END_DISTANCE: f32 = 250.0;
/// Fréchet distance allowed between normalised curves (Hanzi Writer).
const SHAPE: f32 = 0.4;
/// The drawn length must be at least this share of the model's (Hanzi Writer), with
/// `LENGTH_PAD` units added to both so that short strokes are judged less strictly.
const MIN_LENGTH: f32 = 0.35;
const LENGTH_PAD: f32 = 25.0;
/// The drawn length may be at most this many times the model's, with `MAX_LENGTH_PAD` added.
const MAX_LENGTH: f32 = 2.2;
const MAX_LENGTH_PAD: f32 = 40.0;
/// Mean cosine needed between matching parts of the two lines.
const DIRECTION: f32 = 0.3;
/// A stroke shorter than this is nearly straight, and its direction is the line between its ends.
const SHORT: f32 = 285.0;
/// Cosine needed for a short stroke: at most 55 degrees away.
const SHORT_DIRECTION: f32 = 0.57;
/// Cosine needed for a short stroke that is level or rises to the right: at most 40 degrees away,
/// because a steeper line is another stroke. A dot has no such neighbour.
const LEVEL_DIRECTION: f32 = 0.766;
/// The steepest fall of a level stroke, 20 degrees. A dot falls more steeply.
const LEVEL_SLOPE: f32 = -0.364;
/// How much the bow of a line may differ from the model's, as a share of its length. Hanzi
/// Writer has no such test, and accepts a straight line for a 豎折 and a large wave for a 橫.
const BOW: f32 = 0.12;
/// Unsteadiness of a hand in units. It matters more for the shape of a short stroke.
const WOBBLE: f32 = 15.0;
/// Share of the model's hook that must be drawn.
const HOOK: f32 = 0.3;
/// A hook shorter than this that the model does not have is ignored.
const FLICK: f32 = 80.0;
/// When the expected stroke fits, a later stroke must be this many times nearer before the
/// drawing counts as the later stroke.
const MUCH_NEARER: f32 = 0.3;
/// A drawing farther than this from the expected stroke is not explained by a shift of 5 percent
/// and an unsteady hand, so a later stroke then needs to be only `NEARER` times as far away.
const OWN_ERROR: f32 = 80.0;
const NEARER: f32 = 0.7;
/// Points used for each comparison.
const N: usize = 48;

/// Settings for grading.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opts {
    /// 1.0 is normal. A larger number accepts less accurate strokes.
    pub leniency: f32,
    /// When false, only place, direction and length count, not the shape of the line.
    pub check_shape: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { leniency: 1.0, check_shape: true }
    }
}

/// The result for one drawn stroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrokeVerdict {
    Correct,
    /// The drawing is a stroke that comes later.
    WrongOrder {
        /// Index of the later stroke, counted from 0.
        matches: usize,
    },
    /// The right stroke, drawn from its end to its start.
    WrongDirection,
    WrongShape,
}

/// A line prepared for comparison: even spacing and less noise from the hand or the device.
struct Line {
    points: Vec<Pt>,
    length: f32,
    normal: Vec<Pt>,
}

impl Line {
    fn new(raw: &[Pt]) -> Option<Line> {
        let mut clean: Vec<Pt> = Vec::with_capacity(raw.len());
        let finite = raw.iter().filter(|p| p[0].is_finite() && p[1].is_finite());
        for p in finite.clone() {
            // A resting pen sends many points with tiny movements, which would add length.
            if clean.last().is_none_or(|q| distance(*p, *q) >= 6.0) {
                clean.push(*p);
            }
        }
        let last = *finite.clone().next_back()?;
        if clean.len() > 1 {
            let end = clean.len() - 1;
            clean[end] = last;
        } else if clean[0] != last {
            clean.push(last);
        }
        let clean = simplify(&clean, 5.0);
        let rough = length(&clean);
        if clean.len() < 2 || rough <= 0.0 {
            return None;
        }
        // Spacing of at least 20 units keeps the direction of each step larger than the noise.
        let steps = ((rough / 20.0) as usize).clamp(4, N);
        let mut points = resample(&clean, steps);
        for _ in 0..2 {
            let before = points.clone();
            for i in 1..points.len() - 1 {
                let sides = add(before[i - 1], before[i + 1]);
                points[i] = scale(add(sides, scale(before[i], 2.0)), 0.25);
            }
        }
        let length = length(&points);
        let points = resample(&points, N);
        (length > 0.0).then(|| Line { normal: normalize(&points), points, length })
    }

    fn reversed(&self) -> Line {
        let back = |v: &[Pt]| v.iter().rev().copied().collect();
        Line { points: back(&self.points), length: self.length, normal: back(&self.normal) }
    }

    fn chord(&self) -> Pt {
        sub(self.points[N - 1], self.points[0])
    }

    fn distance(&self, other: &Line) -> f32 {
        let pairs = self.points.iter().zip(&other.points);
        pairs.map(|(a, b)| distance(*a, *b)).sum::<f32>() / N as f32
    }
}

fn direction_fits(user: &Line, model: &Line) -> bool {
    let chord = cosine(user.chord(), model.chord());
    if model.length < SHORT {
        let way = model.chord();
        let level = way[0] > 0.0 && way[1] > way[0] * LEVEL_SLOPE;
        return chord >= if level { LEVEL_DIRECTION } else { SHORT_DIRECTION };
    }
    let steps = user.points.windows(2).zip(model.points.windows(2));
    let sum: f32 = steps.map(|(u, m)| cosine(sub(u[1], u[0]), sub(m[1], m[0]))).sum();
    sum / (N - 1) as f32 >= DIRECTION
}

fn length_fits(user: &Line, model: &Line, leniency: f32) -> bool {
    let least = (user.length + LENGTH_PAD) * leniency / (model.length + LENGTH_PAD);
    let most = (user.length + MAX_LENGTH_PAD) / (model.length + MAX_LENGTH_PAD);
    least >= MIN_LENGTH && most <= MAX_LENGTH * leniency
}

/// Sine and cosine of the small turns that Hanzi Writer tries before it compares two shapes:
/// 0, 1/32 and 1/16 of pi, both ways.
const TURNS: [(f32, f32); 5] =
    [(0.0, 1.0), (0.098_017_14, 0.995_184_7), (-0.098_017_14, 0.995_184_7), (0.195_090_32, 0.980_785_25), (-0.195_090_32, 0.980_785_25)];

fn shape_fits(user: &Line, model: &Line, leniency: f32) -> bool {
    // Normalised curves have their ends at distance 1 from the centre, so half the length of
    // a straight stroke turns units into normalised distance.
    let limit = SHAPE * leniency + WOBBLE / (model.length / 2.0);
    let near = TURNS.iter().any(|(sin, cos)| {
        let turned: Vec<Pt> = model.normal.iter().map(|p| [cos * p[0] - sin * p[1], sin * p[0] + cos * p[1]]).collect();
        frechet(&user.normal, &turned) <= limit
    });
    near && bow_fits(user, model, leniency) && hook_fits(user, model, leniency)
}

/// How far a line goes to the right and to the left of the straight line between its ends, as
/// shares of its length.
fn bow(line: &Line) -> [f32; 2] {
    let along = unit(line.chord());
    let side = |p: &Pt| cross(along, sub(*p, line.points[0])) / line.length;
    let sides = line.points.iter().map(side);
    sides.fold([0.0, 0.0], |b, s| [b[0].min(s), b[1].max(s)])
}

fn bow_fits(user: &Line, model: &Line, leniency: f32) -> bool {
    // Where the ends nearly meet, as in a circle, the line between them has no useful direction.
    if model.length < SHORT || magnitude(model.chord()) < model.length * 0.25 {
        return true;
    }
    let limit = BOW * leniency + WOBBLE / model.length;
    let (u, m) = (bow(user), bow(model));
    let more = (m[0] - u[0]).max(u[1] - m[1]);
    let less = (u[0] - m[0]).max(m[1] - u[1]);
    // A 撇 written straight is still a 撇, but a 豎折 written straight has lost its corner.
    let cornered = matches!(classify(&model.points), StrokeKind::Hook | StrokeKind::Turn);
    more <= limit && (less <= limit || !cornered)
}

/// How far the last third of a line moves back along a direction before it ends.
fn moved_back(line: &Line, along: Pt) -> f32 {
    let tail = &line.points[N * 2 / 3..];
    let end = dot(line.points[N - 1], along);
    end - tail.iter().map(|p| dot(*p, along)).fold(f32::INFINITY, f32::min)
}

fn hook_fits(user: &Line, model: &Line, leniency: f32) -> bool {
    if model.length < SHORT {
        return true;
    }
    // Each line is asked about the other's hook, so that a short last part that is called a
    // hook in one line and a turn in the other does not count as a difference.
    let shares = |line: &Line, hook: Pt, owner: &Line| {
        let along = unit(hook);
        moved_back(line, along) * leniency >= moved_back(owner, along) * HOOK
    };
    let drawn = end_hook(&model.points).is_none_or(|hook| shares(user, hook, model));
    // A short flick when the pen is lifted is not a hook.
    let added = end_hook(&user.points).filter(|hook| magnitude(*hook) >= FLICK * leniency).is_some_and(|hook| !shares(model, hook, user));
    drawn && !added
}

/// Whether a drawn line passes every test for a model stroke.
fn fits(user: &Line, model: &Line, index: usize, opts: &Opts) -> bool {
    let lenient = opts.leniency;
    let reach = if index == 0 { FIRST_DISTANCE } else { NEXT_DISTANCE };
    let ends = [0, N - 1].map(|i| distance(user.points[i], model.points[i]));
    user.distance(model) <= reach * lenient
        && ends.iter().all(|d| *d <= END_DISTANCE * lenient)
        && direction_fits(user, model)
        && length_fits(user, model, lenient)
        && (!opts.check_shape || shape_fits(user, model, lenient))
}

fn sound(opts: &Opts) -> Opts {
    let leniency = if opts.leniency.is_finite() { opts.leniency.clamp(0.1, 10.0) } else { 1.0 };
    Opts { leniency, ..*opts }
}

/// Grades one drawn stroke against stroke `current` (counted from 0). `user` is in glyph
/// coordinates, in drawing order.
///
/// A later stroke is reported when the drawing fits it and does not fit the current stroke, or
/// when it is much nearer to the later stroke, or when it is well away from the current stroke
/// and clearly nearer to the later one. A reversed current stroke is reported as
/// `WrongDirection` unless a later stroke is nearer. A drawing without length, or an index
/// without a stroke, is `WrongShape`.
pub fn grade_stroke(user: &[Pt], data: &StrokeData, current: usize, opts: &Opts) -> StrokeVerdict {
    let opts = sound(opts);
    let model = data.medians.get(current).and_then(|m| Line::new(m));
    let (Some(user), Some(model)) = (Line::new(user), model) else {
        return StrokeVerdict::WrongShape;
    };
    let here = user.distance(&model);
    let right = fits(&user, &model, current, &opts);
    let limit = if !right {
        here
    } else if current > 0 && here > OWN_ERROR * opts.leniency {
        here * NEARER
    } else {
        // The place of the first stroke says little, because the canvas is still empty.
        here * MUCH_NEARER
    };

    // Later strokes use the stricter distance, because their place is judged against this one.
    let nearest_later = |line: &Line, limit: f32| {
        (current + 1..data.medians.len())
            .filter_map(|i| {
                let later = Line::new(&data.medians[i])?;
                let d = line.distance(&later);
                (d < limit && fits(line, &later, i, &opts)).then_some((d, i))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let later = nearest_later(&user, limit);
    if right {
        return match later {
            Some((_, matches)) => StrokeVerdict::WrongOrder { matches },
            None => StrokeVerdict::Correct,
        };
    }
    let back = user.reversed();
    let reversed = fits(&back, &model, current, &opts).then(|| back.distance(&model));
    match (reversed, later) {
        (Some(r), Some((d, matches))) if d < r => StrokeVerdict::WrongOrder { matches },
        (Some(_), _) => StrokeVerdict::WrongDirection,
        (None, Some((_, matches))) => StrokeVerdict::WrongOrder { matches },
        // A later stroke drawn backwards is out of order first of all.
        (None, None) => match nearest_later(&back, here) {
            Some((_, matches)) => StrokeVerdict::WrongOrder { matches },
            None => StrokeVerdict::WrongShape,
        },
    }
}

/// One or two short English sentences about a verdict. `n` is the number of the expected stroke
/// as the learner sees it, counted from 1.
pub fn explain(v: &StrokeVerdict, n: usize) -> String {
    match v {
        StrokeVerdict::Correct => format!("Stroke {n} is right."),
        StrokeVerdict::WrongOrder { matches } => format!("That is stroke {}. Write stroke {n} first.", matches.saturating_add(1)),
        StrokeVerdict::WrongDirection => {
            format!("Stroke {n} goes the other way: start where the green dot is.")
        }
        StrokeVerdict::WrongShape => {
            format!("That does not match stroke {n}. Check its place, length and shape.")
        }
    }
}

/// A finished stroke in a [`CharGrader`].
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// Index of the stroke, counted from 0.
    pub stroke: usize,
    /// Wrong tries before the stroke was finished.
    pub misses: u32,
    /// True when the stroke was filled in by [`CharGrader::force_next`].
    pub forced: bool,
    /// The accepted drawing in glyph coordinates. Empty for a forced stroke.
    pub drawn: Vec<Pt>,
}

/// Grades a character stroke by stroke. It moves on only when a stroke is right.
#[derive(Clone, Debug)]
pub struct CharGrader {
    data: StrokeData,
    opts: Opts,
    misses: u32,
    total: u32,
    marks: Vec<Mark>,
}

impl CharGrader {
    /// Starts at the first stroke.
    pub fn new(data: StrokeData, opts: Opts) -> Self {
        CharGrader { data, opts, misses: 0, total: 0, marks: Vec::new() }
    }

    /// Grades a drawing of the next stroke and moves on when it is right. After the last
    /// stroke it returns `WrongShape` and changes nothing.
    pub fn stroke(&mut self, points: &[Pt]) -> StrokeVerdict {
        if self.done() {
            return StrokeVerdict::WrongShape;
        }
        let verdict = grade_stroke(points, &self.data, self.next_index(), &self.opts);
        if verdict == StrokeVerdict::Correct {
            self.finish(false, points.to_vec());
        } else {
            self.misses += 1;
            self.total += 1;
        }
        verdict
    }

    fn finish(&mut self, forced: bool, drawn: Vec<Pt>) {
        self.marks.push(Mark { stroke: self.marks.len(), misses: std::mem::take(&mut self.misses), forced, drawn });
    }

    /// Index of the stroke that is expected now. Equal to the number of strokes when done.
    pub fn next_index(&self) -> usize {
        self.marks.len()
    }

    /// Whether every stroke is finished.
    pub fn done(&self) -> bool {
        self.marks.len() >= self.data.medians.len()
    }

    /// Wrong tries in the whole character.
    pub fn mistakes(&self) -> u32 {
        self.total
    }

    /// Wrong tries at the stroke that is expected now.
    pub fn misses_on_current(&self) -> u32 {
        self.misses
    }

    /// Finishes the expected stroke without a drawing. Returns false when already done.
    pub fn force_next(&mut self) -> bool {
        let more = !self.done();
        if more {
            self.finish(true, Vec::new());
        }
        more
    }

    /// The finished strokes in order: one for each stroke when the character is done.
    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// The character being graded.
    pub fn data(&self) -> &StrokeData {
        &self.data
    }
}

/// The result for one model stroke in a [`CharReport`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Correct,
    /// Right shape and direction, but drawn too early or too late.
    WrongOrder,
    WrongDirection,
    WrongShape,
    Missing,
}

/// What happened to one model stroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrokeResult {
    /// Index of the model stroke.
    pub stroke: usize,
    /// Index of the drawn stroke that was paired with it.
    pub drawn: Option<usize>,
    /// The most serious fault: shape, then direction, then order.
    pub outcome: Outcome,
    /// False when the stroke was drawn out of order, also when `outcome` names another fault.
    pub in_order: bool,
}

/// The result for a whole character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharReport {
    /// One entry for each model stroke.
    pub strokes: Vec<StrokeResult>,
    /// Indexes of drawn strokes that belong to no model stroke.
    pub extra: Vec<usize>,
}

impl CharReport {
    /// Number of correct strokes.
    pub fn correct(&self) -> usize {
        let right = |s: &&StrokeResult| s.outcome == Outcome::Correct;
        self.strokes.iter().filter(right).count()
    }

    /// Whether every stroke is correct and nothing extra was drawn.
    pub fn perfect(&self) -> bool {
        self.extra.is_empty() && self.correct() == self.strokes.len()
    }
}

/// Largest mean distance, in units, at which a drawn stroke is paired with a model stroke.
const PAIR_LIMIT: f32 = 300.0;
/// Added to the distance of a pair that only fits backwards, or does not fit at all. Two
/// neighbouring strokes of the same kind are often about 120 units apart.
const BACKWARDS_COST: f32 = 30.0;
const MISFIT_COST: f32 = 120.0;

/// Grades a whole character written freely. Each drawn stroke is paired with at most one model
/// stroke so that the total distance is as small as possible; then shape, direction and order
/// are compared. The strokes reported as out of order are the fewest that would have to move.
pub fn grade_character(strokes: &[Vec<Pt>], data: &StrokeData, opts: &Opts) -> CharReport {
    let opts = sound(opts);
    let models: Vec<Option<Line>> = data.medians.iter().map(|m| Line::new(m)).collect();
    let drawn: Vec<Option<Line>> = strokes.iter().map(|s| Line::new(s)).collect();
    let (n, m) = (models.len(), drawn.len());

    let pair = |i: usize, j: usize| -> Option<(f32, Outcome)> {
        let (model, user) = (models[i].as_ref()?, drawn[j].as_ref()?);
        let back = user.reversed();
        let (ahead, behind) = (user.distance(model), back.distance(model));
        let (d, outcome) = if fits(user, model, i, &opts) {
            (ahead, Outcome::Correct)
        } else if fits(&back, model, i, &opts) {
            (behind + BACKWARDS_COST, Outcome::WrongDirection)
        } else {
            (ahead.min(behind) + MISFIT_COST, Outcome::WrongShape)
        };
        (d <= PAIR_LIMIT * opts.leniency).then_some((d, outcome))
    };
    let pairs: Vec<Vec<Option<(f32, Outcome)>>> = (0..n).map(|i| (0..m).map(|j| pair(i, j)).collect()).collect();

    // Extra rows and columns stand for "missing" and "extra". Leaving two strokes unpaired must
    // cost more than any allowed pair.
    let alone = f64::from(PAIR_LIMIT * opts.leniency);
    let size = n + m;
    let cost = |i: usize, j: usize| match (i < n, j < m) {
        (true, true) => pairs[i][j].map_or(alone * 4.0, |(d, _)| f64::from(d)),
        (false, false) => 0.0,
        _ => alone,
    };
    let chosen = assign(size, cost);

    let found: Vec<Option<(usize, Outcome)>> = (0..n)
        .map(|i| {
            let j = chosen[i];
            (j < m).then(|| pairs[i][j].map(|(_, o)| (j, o))).flatten()
        })
        .collect();
    let mut used: Vec<(usize, usize)> = found.iter().enumerate().filter_map(|(i, f)| f.map(|(j, _)| (j, i))).collect();
    used.sort_unstable();
    let sequence: Vec<usize> = used.iter().map(|(_, i)| *i).collect();
    let in_order = longest_rising(&sequence);

    CharReport {
        strokes: found
            .iter()
            .enumerate()
            .map(|(stroke, f)| {
                let ordered = f.is_none() || in_order.contains(&stroke);
                StrokeResult {
                    stroke,
                    drawn: f.map(|(j, _)| j),
                    outcome: match f {
                        None => Outcome::Missing,
                        Some((_, Outcome::Correct)) if !ordered => Outcome::WrongOrder,
                        Some((_, o)) => *o,
                    },
                    in_order: ordered,
                }
            })
            .collect(),
        extra: (0..m).filter(|j| !used.iter().any(|(k, _)| k == j)).collect(),
    }
}

/// The longest run of increasing numbers, not necessarily next to each other. Among runs of
/// equal length it takes the smaller numbers, so a stroke drawn too early is the one left out.
fn longest_rising(values: &[usize]) -> Vec<usize> {
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; values.len()];
    for (i, v) in values.iter().enumerate() {
        let at = tails.partition_point(|t| values[*t] < *v);
        before[i] = at.checked_sub(1).map(|k| tails[k]);
        if at == tails.len() {
            tails.push(i);
        } else {
            tails[at] = i;
        }
    }
    let mut out = Vec::new();
    let mut next = tails.last().copied();
    while let Some(i) = next {
        out.push(values[i]);
        next = before[i];
    }
    out.reverse();
    out
}

/// The Hungarian method for a square table of costs: the column for each row, so that the sum
/// of the costs is as small as possible.
fn assign(size: usize, cost: impl Fn(usize, usize) -> f64) -> Vec<usize> {
    // Rows and columns are counted from 1 here; 0 means "none".
    let mut row_price = vec![0.0; size + 1];
    let mut col_price = vec![0.0; size + 1];
    let mut row_of = vec![0; size + 1];
    let mut came_from = vec![0; size + 1];
    for row in 1..=size {
        row_of[0] = row;
        let mut col = 0;
        let mut least = vec![f64::INFINITY; size + 1];
        let mut seen = vec![false; size + 1];
        while row_of[col] != 0 {
            seen[col] = true;
            let r = row_of[col];
            let (mut step, mut next) = (f64::INFINITY, 0);
            for c in 1..=size {
                if seen[c] {
                    continue;
                }
                let left = cost(r - 1, c - 1) - row_price[r] - col_price[c];
                if left < least[c] {
                    least[c] = left;
                    came_from[c] = col;
                }
                if least[c] < step {
                    (step, next) = (least[c], c);
                }
            }
            for c in 0..=size {
                if seen[c] {
                    row_price[row_of[c]] += step;
                    col_price[c] -= step;
                } else {
                    least[c] -= step;
                }
            }
            col = next;
        }
        while col != 0 {
            let previous = came_from[col];
            row_of[col] = row_of[previous];
            col = previous;
        }
    }
    let mut out = vec![0; size];
    for c in 1..=size {
        out[row_of[c] - 1] = c - 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Centre lines of 人: 撇, then 捺.
    fn ren() -> StrokeData {
        StrokeData {
            strokes: vec![String::new(); 2],
            medians: vec![
                vec![[474.0, 748.0], [516.0, 688.0], [402.0, 406.0], [262.0, 236.0], [68.0, 94.0]],
                vec![[471.0, 473.0], [741.0, 154.0], [802.0, 117.0], [982.0, 91.0]],
            ],
        }
    }

    fn back(line: &[Pt]) -> Vec<Pt> {
        line.iter().rev().copied().collect()
    }

    #[test]
    fn verdicts_for_ren() {
        let (d, o) = (ren(), Opts::default());
        assert_eq!(grade_stroke(&d.medians[0], &d, 0, &o), StrokeVerdict::Correct);
        assert_eq!(grade_stroke(&d.medians[1], &d, 0, &o), StrokeVerdict::WrongOrder { matches: 1 });
        assert_eq!(grade_stroke(&back(&d.medians[0]), &d, 0, &o), StrokeVerdict::WrongDirection);
        let flat = [[200.0, 400.0], [800.0, 420.0]];
        assert_eq!(grade_stroke(&flat, &d, 0, &o), StrokeVerdict::WrongShape);
        assert_eq!(grade_stroke(&back(&d.medians[1]), &d, 0, &o), StrokeVerdict::WrongOrder { matches: 1 });
    }

    #[test]
    fn unusable_input_is_a_wrong_shape() {
        let (d, o) = (ren(), Opts::default());
        let nan = [f32::NAN, 1.0];
        for bad in [vec![], vec![[474.0, 748.0]], vec![[1.0, 1.0]; 9], vec![nan; 4]] {
            assert_eq!(grade_stroke(&bad, &d, 0, &o), StrokeVerdict::WrongShape);
        }
        assert_eq!(grade_stroke(&d.medians[0], &d, 7, &o), StrokeVerdict::WrongShape);
        // One bad point in a good stroke is ignored.
        let mut line = d.medians[0].clone();
        line.insert(2, nan);
        assert_eq!(grade_stroke(&line, &d, 0, &o), StrokeVerdict::Correct);
    }

    #[test]
    fn shape_check_can_be_switched_off() {
        let d = ren();
        // A 撇 with a large wave in it.
        let wave = [[500.0, 740.0], [250.0, 700.0], [620.0, 450.0], [120.0, 400.0], [80.0, 100.0]];
        let strict = Opts::default();
        let loose = Opts { check_shape: false, ..strict };
        assert_eq!(grade_stroke(&wave, &d, 0, &strict), StrokeVerdict::WrongShape);
        assert_eq!(grade_stroke(&wave, &d, 0, &loose), StrokeVerdict::Correct);
    }

    #[test]
    fn leniency_accepts_more() {
        let d = ren();
        let off: Vec<Pt> = d.medians[1].iter().map(|p| [p[0] - 200.0, p[1]]).collect();
        let mut o = Opts::default();
        assert_eq!(grade_stroke(&off, &d, 1, &o), StrokeVerdict::WrongShape);
        o.leniency = 1.5;
        assert_eq!(grade_stroke(&off, &d, 1, &o), StrokeVerdict::Correct);
    }

    #[test]
    fn explanations_name_the_stroke() {
        assert_eq!(explain(&StrokeVerdict::WrongDirection, 2), "Stroke 2 goes the other way: start where the green dot is.");
        assert_eq!(explain(&StrokeVerdict::WrongOrder { matches: 3 }, 2), "That is stroke 4. Write stroke 2 first.");
        assert!(explain(&StrokeVerdict::Correct, 1).contains("Stroke 1 is right"));
        assert!(explain(&StrokeVerdict::WrongShape, 5).contains("stroke 5"));
    }

    #[test]
    fn grader_moves_on_only_when_right() {
        let d = ren();
        let mut g = CharGrader::new(d.clone(), Opts::default());
        assert_eq!(g.stroke(&d.medians[1]), StrokeVerdict::WrongOrder { matches: 1 });
        assert_eq!(g.stroke(&back(&d.medians[0])), StrokeVerdict::WrongDirection);
        assert_eq!((g.next_index(), g.misses_on_current(), g.mistakes()), (0, 2, 2));
        assert_eq!(g.stroke(&d.medians[0]), StrokeVerdict::Correct);
        assert_eq!((g.next_index(), g.misses_on_current(), g.mistakes()), (1, 0, 2));
        assert!(!g.done());
        assert!(g.force_next());
        assert!(g.done() && !g.force_next());
        assert_eq!(g.stroke(&d.medians[0]), StrokeVerdict::WrongShape);
        assert_eq!(g.mistakes(), 2);
        let marks = g.marks();
        assert_eq!(marks.len(), 2);
        assert_eq!((marks[0].misses, marks[0].forced), (2, false));
        assert_eq!(marks[0].drawn, d.medians[0]);
        assert!(marks[1].forced && marks[1].drawn.is_empty());
    }

    #[test]
    fn rising_runs_leave_out_the_early_stroke() {
        assert_eq!(longest_rising(&[1, 0, 2]), vec![0, 2]);
        assert_eq!(longest_rising(&[0, 3, 1, 2]), vec![0, 1, 2]);
        assert_eq!(longest_rising(&[2, 1, 0]), vec![0]);
        assert!(longest_rising(&[]).is_empty());
    }

    #[test]
    fn assignment_finds_the_smallest_sum() {
        let cost = [[4.0, 1.0, 3.0], [2.0, 0.0, 5.0], [3.0, 2.0, 2.0]];
        assert_eq!(assign(3, |i, j| cost[i][j]), vec![1, 0, 2]);
        assert!(assign(0, |_, _| 0.0).is_empty());
    }

    #[test]
    fn empty_character_and_empty_page() {
        let o = Opts::default();
        let none = grade_character(&[], &ren(), &o);
        assert!(none.strokes.iter().all(|s| s.outcome == Outcome::Missing));
        let r = grade_character(&ren().medians, &StrokeData::default(), &o);
        assert_eq!(r.extra, vec![0, 1]);
        assert!(CharGrader::new(StrokeData::default(), o).done());
    }
}
