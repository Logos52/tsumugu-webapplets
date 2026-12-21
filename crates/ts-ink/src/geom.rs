use crate::Pt;

pub fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn add(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}

pub fn scale(a: Pt, k: f32) -> Pt {
    [a[0] * k, a[1] * k]
}

pub fn lerp(a: Pt, b: Pt, t: f32) -> Pt {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

pub fn dot(a: Pt, b: Pt) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

pub fn cross(a: Pt, b: Pt) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

pub fn magnitude(a: Pt) -> f32 {
    dot(a, a).sqrt()
}

pub fn unit(a: Pt) -> Pt {
    let m = magnitude(a);
    if m > 0.0 { scale(a, 1.0 / m) } else { [0.0, 0.0] }
}

pub fn distance(a: Pt, b: Pt) -> f32 {
    magnitude(sub(a, b))
}

pub fn length(points: &[Pt]) -> f32 {
    points.windows(2).map(|w| distance(w[0], w[1])).sum()
}

pub fn resample(points: &[Pt], n: usize) -> Vec<Pt> {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    if n == 0 {
        return Vec::new();
    }
    let total = length(points);
    if n == 1 || total <= 0.0 {
        return vec![first; n];
    }
    let mut out = Vec::with_capacity(n);
    out.push(first);
    let step = total / (n - 1) as f32;
    let mut seg = 0;
    let mut before = 0.0;
    let mut seg_len = distance(points[0], points[1]);
    for i in 1..n - 1 {
        let target = step * i as f32;
        while before + seg_len < target && seg + 2 < points.len() {
            before += seg_len;
            seg += 1;
            seg_len = distance(points[seg], points[seg + 1]);
        }
        let t = if seg_len > 0.0 { ((target - before) / seg_len).clamp(0.0, 1.0) } else { 0.0 };
        out.push(lerp(points[seg], points[seg + 1], t));
    }
    out.push(last);
    out
}

pub fn simplify(points: &[Pt], tolerance: f32) -> Vec<Pt> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut todo = vec![(0, points.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let mut worst = (tolerance.max(0.0), 0);
        for (i, p) in points.iter().enumerate().take(b).skip(a + 1) {
            let d = segment_distance(*p, points[a], points[b]);
            if d > worst.0 {
                worst = (d, i);
            }
        }
        if worst.1 > 0 {
            keep[worst.1] = true;
            todo.push((a, worst.1));
            todo.push((worst.1, b));
        }
    }
    points.iter().zip(&keep).filter_map(|(p, k)| k.then_some(*p)).collect()
}

pub fn normalize(points: &[Pt]) -> Vec<Pt> {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let mean = mean(points);
    let (a, b) = (sub(first, mean), sub(last, mean));
    let mut s = ((dot(a, a) + dot(b, b)) / 2.0).sqrt();
    let far = points.iter().map(|p| distance(*p, mean)).fold(0.0, f32::max);
    if s < far * 0.05 {
        s = far;
    }
    let k = if s > 0.0 { 1.0 / s } else { 1.0 };
    points.iter().map(|p| scale(sub(*p, mean), k)).collect()
}

pub fn mean(points: &[Pt]) -> Pt {
    if points.is_empty() {
        return [0.0, 0.0];
    }
    let sum = points.iter().fold([0.0, 0.0], |s, p| add(s, *p));
    scale(sum, 1.0 / points.len() as f32)
}

pub fn frechet(a: &[Pt], b: &[Pt]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return f32::INFINITY;
    }
    let mut prev: Vec<f32> = Vec::new();
    let mut cur: Vec<f32> = Vec::with_capacity(b.len());
    for (i, p) in a.iter().enumerate() {
        cur.clear();
        for (j, q) in b.iter().enumerate() {
            let d = distance(*p, *q);
            let reach = match (i, j) {
                (0, 0) => d,
                (0, _) => cur[j - 1],
                (_, 0) => prev[0],
                _ => prev[j].min(prev[j - 1]).min(cur[j - 1]),
            };
            cur.push(reach.max(d));
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len() - 1]
}

pub fn directions(points: &[Pt]) -> Vec<Pt> {
    points.windows(2).map(|w| sub(w[1], w[0])).filter(|v| magnitude(*v) > 0.0).collect()
}

pub fn cosine(a: Pt, b: Pt) -> f32 {
    let m = magnitude(a) * magnitude(b);
    if m > 0.0 { (dot(a, b) / m).clamp(-1.0, 1.0) } else { 0.0 }
}

pub fn in_polygons(p: Pt, polygons: &[Vec<Pt>]) -> bool {
    polygons.iter().map(|poly| winding(p, poly)).sum::<i32>() != 0
}

pub fn in_polygon(p: Pt, polygon: &[Pt]) -> bool {
    winding(p, polygon) != 0
}

fn winding(p: Pt, polygon: &[Pt]) -> i32 {
    let mut w = 0;
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let side = cross(sub(b, a), sub(p, a));
        if a[1] <= p[1] && b[1] > p[1] && side > 0.0 {
            w += 1;
        } else if a[1] > p[1] && b[1] <= p[1] && side < 0.0 {
            w -= 1;
        }
    }
    w
}

pub fn segment_distance(p: Pt, a: Pt, b: Pt) -> f32 {
    let ab = sub(b, a);
    let len2 = dot(ab, ab);
    let t = if len2 > 0.0 { (dot(sub(p, a), ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
    distance(p, lerp(a, b, t))
}

pub fn polyline_distance(p: Pt, line: &[Pt]) -> f32 {
    match line {
        [] => f32::INFINITY,
        [only] => distance(p, *only),
        _ => line.windows(2).map(|w| segment_distance(p, w[0], w[1])).fold(f32::INFINITY, f32::min),
    }
}

pub fn shape_distance(p: Pt, polygons: &[Vec<Pt>]) -> f32 {
    if in_polygons(p, polygons) {
        return 0.0;
    }
    polygons
        .iter()
        .filter_map(|poly| {
            let closing = segment_distance(p, *poly.last()?, *poly.first()?);
            Some(polyline_distance(p, poly).min(closing))
        })
        .fold(f32::INFINITY, f32::min)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bbox {
    pub min: Pt,
    pub max: Pt,
}

impl Bbox {
    pub fn width(&self) -> f32 {
        self.max[0] - self.min[0]
    }

    pub fn height(&self) -> f32 {
        self.max[1] - self.min[1]
    }

    pub fn centre(&self) -> Pt {
        lerp(self.min, self.max, 0.5)
    }
}

pub fn bbox(points: &[Pt]) -> Option<Bbox> {
    let first = *points.first()?;
    let start = Bbox { min: first, max: first };
    Some(
        points
            .iter()
            .fold(start, |b, p| Bbox { min: [b.min[0].min(p[0]), b.min[1].min(p[1])], max: [b.max[0].max(p[0]), b.max[1].max(p[1])] }),
    )
}

pub(crate) fn corners(points: &[Pt]) -> (Vec<Pt>, Vec<f32>) {
    let tolerance = (length(points) * 0.03).max(10.0);
    let line = simplify(points, tolerance);
    let turns = line.windows(3).map(|w| cosine(sub(w[1], w[0]), sub(w[2], w[1])).acos().to_degrees()).collect();
    (line, turns)
}

pub(crate) fn end_hook(points: &[Pt]) -> Option<Pt> {
    let (line, turns) = corners(points);
    let turn = *turns.last()?;
    let tail = sub(line[line.len() - 1], line[line.len() - 2]);
    let size = magnitude(tail);
    let total = length(&line);
    (turn >= 65.0 && size >= 40.0 && size >= total * 0.08 && size <= total * 0.35).then_some(tail)
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: [Pt; 3] = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];

    #[test]
    fn resample_spaces_points_evenly() {
        let r = resample(&L, 5);
        assert_eq!(r, vec![[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 5.0], [10.0, 10.0]]);
        assert_eq!(resample(&[], 5), Vec::<Pt>::new());
        assert_eq!(resample(&[[3.0, 4.0]], 3), vec![[3.0, 4.0]; 3]);

        let same = [[0.0, 0.0], [0.0, 0.0], [10.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        assert_eq!(resample(&same, 5), r);
    }

    #[test]
    fn simplify_keeps_corners_only() {
        let line = [[0.0, 0.0], [5.0, 0.4], [10.0, 0.0], [10.2, 5.0], [10.0, 10.0]];
        assert_eq!(simplify(&line, 1.0), L.to_vec());
        assert_eq!(simplify(&line, 0.1).len(), 5);
    }

    #[test]
    fn normalize_ignores_place_and_size() {
        let a = normalize(&resample(&L, 20));
        let moved: Vec<Pt> = L.iter().map(|p| [p[0] * 7.0 + 300.0, p[1] * 7.0 - 50.0]).collect();
        let b = normalize(&resample(&moved, 20));
        assert!(frechet(&a, &b) < 1e-3);
        let m = mean(&a);
        assert!(magnitude(m) < 1e-5);
    }

    #[test]
    fn normalize_survives_a_closed_line() {
        let ring = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.0]];
        assert!(normalize(&ring).iter().all(|p| p[0].is_finite() && magnitude(*p) < 3.0));
        assert_eq!(normalize(&[[5.0, 5.0], [5.0, 5.0]]), vec![[0.0, 0.0]; 2]);
    }

    #[test]
    fn frechet_respects_order() {
        let a = [[0.0, 0.0], [5.0, 0.0], [10.0, 0.0]];
        let b = [[0.0, 3.0], [5.0, 3.0], [10.0, 3.0]];
        let mut back = b;
        back.reverse();
        assert_eq!(frechet(&a, &b), 3.0);
        assert!(frechet(&a, &back) > 10.0);
        assert_eq!(frechet(&a, &[]), f32::INFINITY);
    }

    #[test]
    fn cosine_and_directions() {
        assert_eq!(directions(&L), vec![[10.0, 0.0], [0.0, 10.0]]);
        assert_eq!(cosine([2.0, 0.0], [0.0, 5.0]), 0.0);
        assert_eq!(cosine([2.0, 0.0], [-3.0, 0.0]), -1.0);
        assert_eq!(cosine([0.0, 0.0], [1.0, 0.0]), 0.0);
    }

    #[test]
    fn polygon_tests_use_the_non_zero_rule() {
        let outer = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let same_way = vec![[3.0, 3.0], [7.0, 3.0], [7.0, 7.0], [3.0, 7.0]];
        let mut hole = same_way.clone();
        hole.reverse();
        assert!(in_polygon([5.0, 5.0], &outer));
        assert!(!in_polygon([15.0, 5.0], &outer));
        assert!(in_polygons([5.0, 5.0], &[outer.clone(), same_way]));
        let ring = [outer, hole];
        assert!(!in_polygons([5.0, 5.0], &ring));
        assert!((shape_distance([5.0, 5.0], &ring) - 2.0).abs() < 1e-5);
        assert_eq!(shape_distance([1.0, 5.0], &ring), 0.0);
        assert_eq!(shape_distance([-4.0, 5.0], &ring), 4.0);
    }

    #[test]
    fn distances_and_boxes() {
        assert_eq!(segment_distance([5.0, 4.0], [0.0, 0.0], [10.0, 0.0]), 4.0);
        assert_eq!(segment_distance([13.0, 4.0], [0.0, 0.0], [10.0, 0.0]), 5.0);
        assert_eq!(polyline_distance([12.0, 5.0], &L), 2.0);
        let b = bbox(&L).expect("three points");
        assert_eq!((b.width(), b.height(), b.centre()), (10.0, 10.0, [5.0, 5.0]));
        assert!(bbox(&[]).is_none());
    }

    #[test]
    fn hooks_are_found_only_at_sharp_ends() {
        let hook = [[475.0, 778.0], [534.0, 727.0], [530.0, 97.0], [505.0, 25.0], [359.0, 112.0]];
        let tail = end_hook(&hook).expect("a hook");
        assert!(tail[0] < 0.0 && tail[1] > 0.0);

        assert!(end_hook(&[[474.0, 748.0], [516.0, 688.0], [402.0, 406.0], [68.0, 94.0]]).is_none());

        let turn = [[146.0, 491.0], [225.0, 484.0], [368.0, 513.0], [400.0, 490.0], [254.0, 234.0], [110.0, 110.0]];
        assert!(end_hook(&turn).is_none());
    }
}
