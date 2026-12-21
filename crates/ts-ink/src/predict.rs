use ts_packs::StrokeData;

use crate::Pt;
use crate::geom::{length, polyline_distance, resample, shape_distance};
use crate::path::flatten;

pub const TOLERANCE: f32 = 40.0;

const LINE_ON_STROKE: f32 = 0.7;
const STROKE_FOLLOWED: f32 = 0.5;
const SAMPLES: usize = 32;

const TAP: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub ok: bool,

    pub score: f32,

    pub distance: f32,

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

fn smallest(distances: &[f32], next: usize) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, d) in distances.iter().enumerate() {
        if d.is_finite() && best.is_none_or(|b| *d < b.1) {
            best = Some((next + i, *d));
        }
    }
    best.map(|b| b.0)
}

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
