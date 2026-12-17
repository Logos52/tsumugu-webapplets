//! Checks on wrong input and on drawings that are close to the limits of each test.

use ts_ink::Pt;
use ts_ink::brush::{Dab, StrokeKind, Style, classify, model_dabs, ribbon};
use ts_ink::geom::{add, lerp, resample, sub};
use ts_ink::grid::GridKind;
use ts_ink::matcher::{Opts, StrokeVerdict, grade_character, grade_stroke};
use ts_ink::path::{flatten, parse};
use ts_ink::raster::{Mask, overlap};
use ts_ink::sheet::{Reading, SheetItem, SheetOpts, pages, tone_colour};
use ts_ink::{place, predict};
use ts_packs::{StrokeData, StrokePack};

fn pack() -> StrokePack {
    serde_json::from_str(include_str!("data/strokes-sample.json")).expect("sample data")
}

fn shifted(line: &[Pt], by: Pt) -> Vec<Pt> {
    line.iter().map(|p| add(*p, by)).collect()
}

fn only(median: &[Pt]) -> StrokeData {
    StrokeData { strokes: vec![String::new()], medians: vec![median.to_vec()] }
}

fn ends(line: &[Pt]) -> (Pt, Pt) {
    (line[0], line[line.len() - 1])
}

/// A line with a wave to both sides, each a quarter of the distance between its ends.
fn wave(line: &[Pt]) -> Vec<Pt> {
    let (a, b) = ends(line);
    let side = [-(b[1] - a[1]) / 4.0, (b[0] - a[0]) / 4.0];
    let sharp = [a, add(lerp(a, b, 0.25), side), sub(lerp(a, b, 0.75), side), b];
    resample(&sharp, 60)
}

#[test]
fn a_large_wave_is_not_a_straight_stroke() {
    let pack = pack();
    for (c, i) in [("一", 0), ("大", 0), ("我", 1), ("大", 1), ("人", 1)] {
        let data = &pack[c];
        let v = grade_stroke(&wave(&data.medians[i]), data, i, &Opts::default());
        assert_eq!(v, StrokeVerdict::WrongShape, "{c} {i}");
    }
}

#[test]
fn a_straight_line_is_not_a_stroke_with_a_corner() {
    // The 豎曲 of 七 in Taiwan print: down, then right, without a hook.
    let qi = only(&[[430.0, 800.0], [430.0, 160.0], [500.0, 110.0], [860.0, 110.0]]);
    let (a, b) = ends(&qi.medians[0]);
    let o = Opts::default();
    assert_eq!(grade_stroke(&qi.medians[0], &qi, 0, &o), StrokeVerdict::Correct);
    assert_eq!(grade_stroke(&resample(&[a, b], 40), &qi, 0, &o), StrokeVerdict::WrongShape);
    // Every hook and corner in the sample.
    for (c, data) in &pack() {
        for (i, line) in data.medians.iter().enumerate() {
            if matches!(classify(line), StrokeKind::Hook | StrokeKind::Turn) {
                let (a, b) = ends(line);
                let v = grade_stroke(&resample(&[a, b], 40), data, i, &o);
                assert_ne!(v, StrokeVerdict::Correct, "{c} {i}");
            }
        }
    }
}

#[test]
fn a_falling_stroke_may_be_written_straight() {
    // A beginner writes 撇, 捺 and 提 with less curve than the printed form.
    let pack = pack();
    for (c, i) in [("人", 0), ("大", 1), ("人", 1), ("我", 3), ("必", 4)] {
        let data = &pack[c];
        let (a, b) = ends(&data.medians[i]);
        let v = grade_stroke(&resample(&[a, b], 30), data, i, &Opts::default());
        assert_eq!(v, StrokeVerdict::Correct, "{c} {i}");
    }
}

#[test]
fn a_short_level_stroke_is_not_a_slanted_one() {
    // The third stroke of 馬 is a short 橫. Turned by 45 degrees it is 提 or 點.
    let pack = pack();
    let data = &pack["馬"];
    let (a, b) = ends(&data.medians[2]);
    let middle = lerp(a, b, 0.5);
    for angle in [45.0_f32, -45.0] {
        let (sin, cos) = angle.to_radians().sin_cos();
        let turned = [a, b].map(|p| {
            let v = sub(p, middle);
            add(middle, [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos])
        });
        let v = grade_stroke(&resample(&turned, 20), data, 2, &Opts::default());
        assert_ne!(v, StrokeVerdict::Correct, "{angle}");
    }
}

#[test]
fn a_later_stroke_a_little_off_its_place_is_still_the_wrong_order() {
    // Strokes 2, 3 and 4 of 馬 are three 橫, one above the other.
    let pack = pack();
    let data = &pack["馬"];
    let o = Opts::default();
    for (current, drawn) in [(1, 2), (2, 3)] {
        for by in [[40.0, 0.0], [-40.0, 0.0], [0.0, -30.0], [0.0, 30.0]] {
            let line = shifted(&data.medians[drawn], by);
            assert_eq!(
                grade_stroke(&line, data, current, &o),
                StrokeVerdict::WrongOrder { matches: drawn },
                "stroke {drawn} moved by {by:?}"
            );
            assert_eq!(grade_stroke(&line, data, drawn, &o), StrokeVerdict::Correct);
        }
    }
}

#[test]
fn broken_stroke_data_does_not_stop_the_program() {
    let nan = f32::NAN;
    let data = StrokeData { strokes: vec!["junk".into(), String::new()], medians: vec![vec![], vec![[nan, 1.0]; 3]] };
    let drawn = [vec![[0.0, 0.0], [90.0, 90.0]], vec![[5.0, 5.0]]];
    let report = grade_character(&drawn, &data, &Opts::default());
    assert_eq!((report.correct(), report.extra.len()), (0, 2));
    assert!(place::check(&drawn, &data, GridKind::Mi).is_empty());
    assert!(!predict::tap([1.0, 1.0], &data, 0, 40.0).ok);
    assert!(!predict::line(&drawn[0], &data, 0, 40.0).ok);
    assert_eq!(classify(&[[nan, 1.0], [1.0, 1.0]]), StrokeKind::Dot);
    assert!(model_dabs(&[[nan, 1.0], [1.0, 1.0]], StrokeKind::Dot).is_empty());
    assert_eq!(Mask::from_strokes(&data, 64, 2.0).count(), 0);
}

#[test]
fn numbers_out_of_range_are_errors_and_not_infinity() {
    for d in ["M3e38 0l3e38 0", "M3e38 0h3e38", "M0 0C3e38 0 3e38 3e38 0 3e38", "M0 0A3e38 3e38 0 0 1 10 10"] {
        assert!(parse(d, 0.5).is_err(), "{d}");
        assert!(flatten(d, 0.5).iter().flatten().flatten().all(|v| v.is_finite()));
    }
    let tiny = parse("M0 0A1e-30 1e-30 0 0 1 100 0", 0.5).expect("valid");
    assert!(tiny.iter().flatten().flatten().all(|v| v.is_finite()));
}

#[test]
fn a_tilted_ellipse_has_the_right_points() {
    // Half of an ellipse with radii 50 and 20, turned by 90 degrees: from the top to the bottom
    // of its long axis. Its widest point is 20 to the side of the centre.
    let line = &parse("M0 0A50 20 90 0 1 0 100", 0.05).expect("valid")[0];
    let most = line.iter().map(|p| p[0]).fold(0.0, f32::max);
    assert!((most - 20.0).abs() < 0.1, "{most}");
    for p in line {
        let on = (p[0] / 20.0).powi(2) + ((p[1] - 50.0) / 50.0).powi(2);
        assert!((on - 1.0).abs() < 0.01, "{p:?}");
    }
}

#[test]
fn a_tap_with_a_down_and_an_up_event_is_a_tap() {
    let pack = pack();
    let data = &pack["大"];
    let p = resample(&data.medians[0], 3)[1];
    for points in [vec![p, p], vec![p, add(p, [6.0, 4.0]), add(p, [3.0, 1.0])]] {
        let hit = predict::line(&points, data, 0, predict::TOLERANCE);
        assert_eq!(hit, predict::tap(p, data, 0, predict::TOLERANCE));
        assert!(hit.ok);
    }
}

#[test]
fn ribbon_size_is_checked() {
    let dabs: Vec<Dab> = (0..50).map(|i| Dab { p: [i as f32 * 20.0, 0.0], t: f64::from(i) * 8.0, pressure: 0.5, pen: false }).collect();
    let outline = |size| {
        let style = Style { size, ..Style::default() };
        ribbon(&dabs, &style)
    };
    for size in [0.0, -4.0, f32::NAN, f32::INFINITY] {
        assert!(outline(size).is_empty(), "{size}");
    }
    let hairline = outline(0.001);
    assert!(!hairline.is_empty() && hairline.len() < 30_000);
}

#[test]
fn scribbling_over_everything_scores_low() {
    let data = &pack()["永"];
    let model = Mask::from_strokes(data, 200, 8.0);
    let mut scribble = Mask::new(200);
    for i in 0..20 {
        let y = i as f32 * 10.0;
        scribble.stroke_line(&[[5.0, y], [195.0, y + 10.0]], 8.0);
    }
    let o = overlap(&model, &scribble);
    assert!(o.covered > 0.95 && o.score < 60, "{o:?}");
}

#[test]
fn ids_on_a_page_are_unique() {
    let pack = pack();
    let item =
        SheetItem { c: "人".into(), data: pack["人"].clone(), zy: "ㄖㄣˊ".into(), py: "rén".into(), en: "person".into(), tone: 2 };
    for grid in GridKind::ALL {
        for cell_mm in [8.0, 18.0] {
            let opts = SheetOpts { grid, cell_mm, tone_colours: true, reading: Reading::Pinyin, ..SheetOpts::default() };
            let page = pages(&[item.clone(), item.clone()], &opts).remove(0);
            let mut ids: Vec<&str> = page.split(" id=\"").skip(1).filter_map(|s| s.split('"').next()).collect();
            let all = ids.len();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), all, "{grid:?} {cell_mm}");
            let label = format!("<tspan fill=\"{}\">rén</tspan>", tone_colour(2));
            assert_eq!(page.matches(&label).count(), 2);
        }
    }
}
