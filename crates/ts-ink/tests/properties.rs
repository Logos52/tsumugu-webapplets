use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use ts_ink::Pt;
use ts_ink::geom::{distance, frechet, length, normalize, resample, unit};
use ts_ink::homography::{apply, from_corners, invert};

fn cfg() -> Config {
    Config { cases: 64, failure_persistence: None, rng_seed: RngSeed::Fixed(0x5453_5553_0004), ..Config::default() }
}

fn coord() -> impl Strategy<Value = f32> {
    -200.0f32..200.0
}

fn point() -> impl Strategy<Value = Pt> {
    (coord(), coord()).prop_map(|(x, y)| [x, y])
}

fn line() -> impl Strategy<Value = Vec<Pt>> {
    prop::collection::vec(point(), 1..12)
}

proptest! {
    #![proptest_config(cfg())]

    #[test]
    fn distance_is_symmetric_and_finite(a in point(), b in point()) {
        let d = distance(a, b);
        prop_assert!(d.is_finite() && d >= 0.0);
        prop_assert_eq!(d, distance(b, a));
        prop_assert_eq!(distance(a, a), 0.0);
    }

    #[test]
    fn frechet_of_a_line_with_itself_is_zero(line in line()) {
        let d = frechet(&line, &line);
        prop_assert!(d.is_finite() && d.abs() < 1e-3, "{d}");
        prop_assert!(length(&line).is_finite());
    }

    #[test]
    fn resample_keeps_the_ends_and_the_count(line in line(), n in 2usize..16) {
        let out = resample(&line, n);
        prop_assert_eq!(out.len(), n);
        prop_assert_eq!(out[0], line[0]);
        prop_assert_eq!(*out.last().unwrap(), *line.last().unwrap());
        prop_assert!(out.iter().flatten().all(|v| v.is_finite()));
    }

    #[test]
    fn normalize_and_unit_stay_finite(line in line(), v in point()) {
        let out = normalize(&line);
        prop_assert_eq!(out.len(), line.len());
        prop_assert!(out.iter().flatten().all(|x| x.is_finite()));
        let u = unit(v);
        prop_assert!(u[0].is_finite() && u[1].is_finite());
        let m = (u[0] * u[0] + u[1] * u[1]).sqrt();
        prop_assert!(m < 1e-3 || (m - 1.0).abs() < 1e-3, "{m}");
    }

    #[test]
    fn homography_round_trips_a_square(dx in -20.0f32..20.0, dy in -20.0f32..20.0, scale in 0.5f32..2.0) {
        let src = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let dst = src.map(|p| [p[0] * scale + dx, p[1] * scale + dy]);
        let map = from_corners(src, dst).unwrap();
        let back = invert(&map).unwrap();
        for p in src {
            let q = apply(&map, p).unwrap();
            let r = apply(&back, q).unwrap();
            prop_assert!((r[0] - p[0]).abs() < 0.05 && (r[1] - p[1]).abs() < 0.05, "{r:?} {p:?}");
        }
    }
}

#[test]
fn a_line_of_one_point_has_no_length_and_resamples_to_itself() {
    let line = [[3.0, 4.0]];
    assert_eq!(length(&line), 0.0);
    assert_eq!(resample(&line, 4), vec![[3.0, 4.0]; 4]);
}
