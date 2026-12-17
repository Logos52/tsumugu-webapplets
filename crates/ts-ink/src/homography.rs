//! The projective map between two four-cornered shapes, for straightening a photographed page.
//!
//! A map is nine numbers in rows: `[a, b, c, d, e, f, g, h, i]` sends `(x, y)` to
//! `((ax + by + c) / w, (dx + ey + f) / w)` with `w = gx + hy + i`.

use crate::Pt;

type M = [f64; 9];

/// The map that sends each `src` corner to the `dst` corner with the same index. Corners go
/// around the shape in either direction. Returns `None` when a shape has corners that are not
/// finite, nearly on one line, or not in order around a convex shape.
pub fn from_corners(src: [Pt; 4], dst: [Pt; 4]) -> Option<[f32; 9]> {
    if !is_sound(&src) || !is_sound(&dst) {
        return None;
    }
    let map = multiply(&from_square(&dst)?, &inverse(&from_square(&src)?)?);
    to_f32(&map)
}

/// Sends a point through the map. `None` when the point has no finite image.
pub fn apply(h: &[f32; 9], p: Pt) -> Option<Pt> {
    let h = h.map(f64::from);
    let (x, y) = (f64::from(p[0]), f64::from(p[1]));
    let w = h[6] * x + h[7] * y + h[8];
    let size = (h[6] * x).abs() + (h[7] * y).abs() + h[8].abs();
    if !w.is_finite() || w.abs() <= size * 1e-9 {
        return None;
    }
    let q = [((h[0] * x + h[1] * y + h[2]) / w) as f32, ((h[3] * x + h[4] * y + h[5]) / w) as f32];
    (q[0].is_finite() && q[1].is_finite()).then_some(q)
}

/// The map in the other direction, or `None` when there is none.
pub fn invert(h: &[f32; 9]) -> Option<[f32; 9]> {
    to_f32(&inverse(&h.map(f64::from))?)
}

/// Every three neighbouring corners must turn the same way, and each turn must have an area
/// that is not tiny compared with the whole shape.
fn is_sound(c: &[Pt; 4]) -> bool {
    if c.iter().flatten().any(|v| !v.is_finite()) {
        return false;
    }
    let c = c.map(|p| [f64::from(p[0]), f64::from(p[1])]);
    let side = |i: usize| {
        let (a, b) = (c[i % 4], c[(i + 1) % 4]);
        [b[0] - a[0], b[1] - a[1]]
    };
    let longest = (0..4).map(|i| side(i)[0].powi(2) + side(i)[1].powi(2)).fold(0.0, f64::max);
    let turns: [f64; 4] = std::array::from_fn(|i| {
        let (a, b) = (side(i), side(i + 1));
        a[0] * b[1] - a[1] * b[0]
    });
    let least = longest * 1e-3;
    turns.iter().all(|t| *t > least) || turns.iter().all(|t| *t < -least)
}

/// The map from the unit square to a four-cornered shape.
fn from_square(q: &[Pt; 4]) -> Option<M> {
    let q = q.map(|p| [f64::from(p[0]), f64::from(p[1])]);
    let d1 = [q[1][0] - q[2][0], q[1][1] - q[2][1]];
    let d2 = [q[3][0] - q[2][0], q[3][1] - q[2][1]];
    let s = [q[0][0] - q[1][0] + q[2][0] - q[3][0], q[0][1] - q[1][1] + q[2][1] - q[3][1]];
    let den = d1[0] * d2[1] - d2[0] * d1[1];
    if den == 0.0 {
        return None;
    }
    let g = (s[0] * d2[1] - d2[0] * s[1]) / den;
    let h = (d1[0] * s[1] - s[0] * d1[1]) / den;
    Some([
        q[1][0] - q[0][0] + g * q[1][0],
        q[3][0] - q[0][0] + h * q[3][0],
        q[0][0],
        q[1][1] - q[0][1] + g * q[1][1],
        q[3][1] - q[0][1] + h * q[3][1],
        q[0][1],
        g,
        h,
        1.0,
    ])
}

fn multiply(a: &M, b: &M) -> M {
    std::array::from_fn(|i| {
        let (row, col) = (i / 3, i % 3);
        (0..3).map(|k| a[row * 3 + k] * b[k * 3 + col]).sum()
    })
}

fn inverse(m: &M) -> Option<M> {
    let c = |a: usize, b: usize, c: usize, d: usize| m[a] * m[b] - m[c] * m[d];
    let adjoint = [
        c(4, 8, 5, 7),
        c(2, 7, 1, 8),
        c(1, 5, 2, 4),
        c(5, 6, 3, 8),
        c(0, 8, 2, 6),
        c(2, 3, 0, 5),
        c(3, 7, 4, 6),
        c(1, 6, 0, 7),
        c(0, 4, 1, 3),
    ];
    let det = m[0] * adjoint[0] + m[1] * adjoint[3] + m[2] * adjoint[6];
    let size = (m[0] * adjoint[0]).abs() + (m[1] * adjoint[3]).abs() + (m[2] * adjoint[6]).abs();
    if !det.is_finite() || det.abs() <= size * 1e-10 {
        return None;
    }
    Some(adjoint.map(|v| v / det))
}

/// A map keeps its meaning when every number is multiplied by the same amount. The last number
/// is made 1 when it is large enough to divide by; otherwise the largest number is made 1.
fn to_f32(m: &M) -> Option<[f32; 9]> {
    let largest = m.iter().fold(0.0_f64, |a, v| a.max(v.abs()));
    if !largest.is_finite() || largest == 0.0 {
        return None;
    }
    let by = if m[8].abs() > largest * 1e-9 { m[8] } else { largest };
    let out = m.map(|v| (v / by) as f32);
    out.iter().all(|v| v.is_finite()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::distance;

    const PAGE: [Pt; 4] = [[0.0, 0.0], [1000.0, 0.0], [1000.0, 1400.0], [0.0, 1400.0]];
    const PHOTO: [Pt; 4] = [[212.0, 148.0], [1730.0, 260.0], [1611.0, 2388.0], [95.0, 2202.0]];

    #[test]
    fn corners_go_to_corners() {
        let h = from_corners(PHOTO, PAGE).expect("a sound page");
        for (p, q) in PHOTO.iter().zip(PAGE) {
            let got = apply(&h, *p).expect("finite");
            assert!(distance(got, q) < 0.05, "{got:?} {q:?}");
        }
    }

    #[test]
    fn straight_lines_stay_straight_and_diagonals_cross() {
        // The centre of the page is where its diagonals cross, also in the photo.
        let h = from_corners(PAGE, PHOTO).expect("a sound page");
        let c = apply(&h, [500.0, 700.0]).expect("finite");
        for (a, b) in [(0, 2), (1, 3)] {
            assert!(crate::geom::segment_distance(c, PHOTO[a], PHOTO[b]) < 0.05);
        }
    }

    #[test]
    fn inverse_returns_to_the_start() {
        let h = from_corners(PHOTO, PAGE).expect("a sound page");
        let back = invert(&h).expect("an inverse");
        for p in [[400.0, 500.0], [1500.0, 2000.0]] {
            let there = apply(&h, p).expect("finite");
            assert!(distance(apply(&back, there).expect("finite"), p) < 0.1);
        }
        assert!(invert(&[1.0, 2.0, 3.0, 2.0, 4.0, 6.0, 0.0, 0.0, 1.0]).is_none());
    }

    #[test]
    fn a_square_moved_is_a_plain_shift() {
        let moved = PAGE.map(|p| [p[0] + 30.0, p[1] - 20.0]);
        let h = from_corners(PAGE, moved).expect("sound");
        let want = [1.0, 0.0, 30.0, 0.0, 1.0, -20.0, 0.0, 0.0, 1.0];
        assert!(h.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-4), "{h:?}");
    }

    #[test]
    fn bad_corners_are_refused() {
        let line = [[0.0, 0.0], [10.0, 0.0], [20.0, 0.0], [30.0, 0.0]];
        let three = [[0.0, 0.0], [500.0, 0.0], [1000.0, 0.0], [500.0, 800.0]];
        let crossed = [PAGE[0], PAGE[2], PAGE[1], PAGE[3]];
        let same = [PAGE[0], PAGE[0], PAGE[2], PAGE[3]];
        let dented = [PAGE[0], PAGE[1], [200.0, 200.0], PAGE[3]];
        let mut nan = PAGE;
        nan[1][0] = f32::NAN;
        for bad in [line, three, crossed, same, dented, nan] {
            assert!(from_corners(bad, PAGE).is_none(), "{bad:?}");
            assert!(from_corners(PAGE, bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_point_on_the_horizon_has_no_image() {
        assert!(apply(&[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -5.0], [5.0, 1.0]).is_none());
    }
}
