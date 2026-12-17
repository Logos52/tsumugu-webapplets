//! Checks an answer to "where does the next stroke go?".

use ts_packs::StrokeData;

use crate::Pt;
use crate::geom::{length, polyline_distance, resample, shape_distance};
use crate::path::flatten;

/// A usual tolerance in glyph units, about 4 percent of the box.
pub const TOLERANCE: f32 = 40.0;

/// Share of a drawn line that must be on the stroke, and share of the stroke it must follow.
const LINE_ON_STROKE: f32 = 0.7;
const STROKE_FOLLOWED: f32 = 0.5;
const SAMPLES: usize = 32;
/// A line shorter than this, in units, is a tap. A finger that only taps still sends a point
/// when it goes down, some when it trembles, and one when it goes up.
const TAP: f32 = 24.0;

/// The result of a tap or a drawn line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Whether the answer is the next stroke.
    pub ok: bool,
    /// 1 on the stroke, falling to 0 at the tolerance. For a line, the mean over the line
    /// multiplied by the share of the stroke that the line follows.
    pub score: f32,
    /// Distance in units from the next stroke: 0 inside its outline. For a line, the mean.
    pub distance: f32,
    /// Index of the nearest stroke among the next one and those after it. Useful for telling
    /// the learner which stroke was chosen.
    pub nearest: Option<usize>,
}

const MISS: Hit = Hit { ok: false, score: 0.0, distance: f32::INFINITY, nearest: None };

fn outlines(data: &StrokeData, next: usize) -> Vec<Vec<Vec<Pt>>> {
    let left = data.strokes.iter().skip(next);
    left.map(|s| flatten(s, 2.0)).collect()
}

fn falloff(d: f32, tolerance: f32) -> f32 {
    if d <= 0.0 { 1.0 } else { (1.0 - d / tolerance.max(f32::MIN_POSITIVE)).max(0.0) }
}

/// The first smallest distance, so that the next stroke wins when two strokes are equally near.
fn smallest(distances: &[f32], next: usize) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, d) in distances.iter().enumerate() {
        if d.is_finite() && best.is_none_or(|b| *d < b.1) {
            best = Some((next + i, *d));
        }
    }
    best.map(|b| b.0)
}

/// Scores a tap at `p` in glyph coordinates. It is right when it is within `tolerance` units of
/// stroke `next` and no later stroke is nearer. Strokes before `next` are ignored, because they
/// are already on the page.
pub fn tap(p: Pt, data: &StrokeData, next: usize, tolerance: f32) -> Hit {
    if !(p[0].is_finite() && p[1].is_finite()) {
        return MISS;
    }
    let distances: Vec<f32> = outlines(data, next).iter().map(|o| shape_distance(p, o)).collect();
    let Some(&distance) = distances.first() else {
        return MISS;
    };
    let nearest = smallest(&distances, next);
    Hit { ok: distance <= tolerance.max(0.0) && nearest == Some(next), score: falloff(distance, tolerance), distance, nearest }
}

/// Scores a line drawn where the learner expects stroke `next`, in either direction. At least 70
/// percent of the line must be within `tolerance` units of the stroke, the line must follow at
/// least half of the stroke, and no later stroke may be nearer. A line shorter than 24 units, or a
/// single point, is a [`tap`] at its first point.
pub fn line(points: &[Pt], data: &StrokeData, next: usize, tolerance: f32) -> Hit {
    if points.iter().flatten().any(|v| !v.is_finite()) {
        return MISS;
    }
    if let Some(first) = points.first().filter(|_| length(points) < TAP) {
        return tap(*first, data, next, tolerance);
    }
    let drawn = resample(points, SAMPLES);
    let Some(median) = data.medians.get(next).filter(|_| !drawn.is_empty()) else {
        return MISS;
    };
    let shapes = outlines(data, next);
    let mean = |shape: &Vec<Vec<Pt>>| drawn.iter().map(|p| shape_distance(*p, shape)).sum::<f32>() / SAMPLES as f32;
    let distances: Vec<f32> = shapes.iter().map(mean).collect();
    let (Some(&distance), Some(shape)) = (distances.first(), shapes.first()) else {
        return MISS;
    };
    let near: Vec<f32> = drawn.iter().map(|p| shape_distance(*p, shape)).collect();
    let share = |n: usize| n as f32 / SAMPLES as f32;
    let on = share(near.iter().filter(|d| **d <= tolerance).count());
    // The centre line is inside the outline, so half a stroke width is added to the tolerance.
    let reach = tolerance.max(0.0) + 40.0;
    let model = resample(median, SAMPLES);
    let followed = share(model.iter().filter(|p| polyline_distance(**p, &drawn) <= reach).count());
    let nearest = smallest(&distances, next);
    let score = near.iter().map(|d| falloff(*d, tolerance)).sum::<f32>() / SAMPLES as f32;
    Hit { ok: on >= LINE_ON_STROKE && followed >= STROKE_FOLLOWED && nearest == Some(next), score: score * followed, distance, nearest }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two level bars, 二, as plain rectangles.
    fn er() -> StrokeData {
        StrokeData {
            strokes: vec!["M300 600H700V660H300Z".to_string(), "M150 100H850V160H150Z".to_string()],
            medians: vec![vec![[300.0, 630.0], [700.0, 630.0]], vec![[150.0, 130.0], [850.0, 130.0]]],
        }
    }

    #[test]
    fn taps() {
        let d = er();
        let on = tap([500.0, 630.0], &d, 0, TOLERANCE);
        assert_eq!((on.ok, on.score, on.distance, on.nearest), (true, 1.0, 0.0, Some(0)));
        let edge = tap([500.0, 680.0], &d, 0, TOLERANCE);
        assert!(edge.ok && edge.score == 0.5 && edge.distance == 20.0);
        let far = tap([500.0, 720.0], &d, 0, TOLERANCE);
        assert!(!far.ok && far.score == 0.0 && far.nearest == Some(0));
        let other = tap([500.0, 130.0], &d, 0, TOLERANCE);
        assert!(!other.ok && other.nearest == Some(1));
        // The first stroke is already written, so it does not count any more.
        assert_eq!(tap([500.0, 630.0], &d, 1, TOLERANCE).nearest, Some(1));
        assert_eq!(tap([500.0, 630.0], &d, 2, TOLERANCE), MISS);
        assert_eq!(tap([f32::NAN, 630.0], &d, 0, TOLERANCE), MISS);
    }

    #[test]
    fn lines() {
        let d = er();
        let good = line(&[[320.0, 640.0], [690.0, 625.0]], &d, 0, TOLERANCE);
        assert!(good.ok && good.score > 0.9, "{good:?}");
        assert!(line(&[[690.0, 625.0], [320.0, 640.0]], &d, 0, TOLERANCE).ok);
        let short = line(&[[320.0, 630.0], [400.0, 630.0]], &d, 0, TOLERANCE);
        assert!(!short.ok && short.score < 0.5);
        let across = line(&[[500.0, 900.0], [500.0, 300.0]], &d, 0, TOLERANCE);
        assert!(!across.ok && across.score < 0.2);
        let later = line(&d.medians[1], &d, 0, TOLERANCE);
        assert!(!later.ok && later.nearest == Some(1));
        assert!(line(&[[500.0, 630.0]], &d, 0, TOLERANCE).ok);
        assert_eq!(line(&[], &d, 0, TOLERANCE), MISS);
    }
}
