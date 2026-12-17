//! Checks on real characters from `tests/data/strokes-sample.json`.

use ts_ink::Pt;
use ts_ink::brush::{StrokeKind, Style, classify, model_dabs, ribbon};
use ts_ink::geom::{bbox, in_polygon, length, resample};
use ts_ink::grid::GridKind;
use ts_ink::matcher::{CharGrader, Opts, Outcome, StrokeVerdict, grade_character, grade_stroke};
use ts_ink::path::{View, parse, to_screen};
use ts_ink::raster::{Mask, overlap};
use ts_ink::sheet::{SheetItem, SheetOpts, pages};
use ts_ink::{place, predict};
use ts_packs::{StrokeData, StrokePack};

const CHARS: [&str; 10] = ["必", "馬", "永", "我", "水", "人", "一", "小", "心", "大"];

/// Strokes whose reversed form is almost the same line, so that direction cannot be judged.
/// No stroke of the ten characters is like that.
const SAME_BACKWARDS: [(&str, usize); 0] = [];

fn pack() -> StrokePack {
    let pack: StrokePack = serde_json::from_str(include_str!("data/strokes-sample.json")).expect("sample data");
    assert!(CHARS.iter().all(|c| pack.contains_key(*c)) && pack.len() == CHARS.len());
    pack
}

/// A small repeatable generator (xorshift), so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

/// The line as a hand would draw it: points at uneven distances, each up to `wobble` units
/// away from the line in x and in y.
fn by_hand(line: &[Pt], wobble: f32, r: &mut Random) -> Vec<Pt> {
    let fine = resample(line, 200);
    let mut out = Vec::new();
    let mut at = 0.0;
    while at < 199.0 {
        out.push(fine[at as usize]);
        // Slow at first and fast later, or the other way, with events at regular times.
        at += r.between(0.5, 14.0);
    }
    out.push(fine[199]);
    for p in &mut out {
        p[0] += r.between(-wobble, wobble);
        p[1] += r.between(-wobble, wobble);
    }
    out
}

fn moved(line: &[Pt], centre: Pt, scale: f32, shift: Pt) -> Vec<Pt> {
    line.iter().map(|p| [centre[0] + (p[0] - centre[0]) * scale + shift[0], centre[1] + (p[1] - centre[1]) * scale + shift[1]]).collect()
}

fn back(line: &[Pt]) -> Vec<Pt> {
    line.iter().rev().copied().collect()
}

fn each_stroke(mut f: impl FnMut(&str, usize, &[Pt], &StrokeData)) {
    for (c, data) in &pack() {
        assert_eq!(data.strokes.len(), data.medians.len());
        for (i, line) in data.medians.iter().enumerate() {
            f(c, i, line, data);
        }
    }
}

#[test]
fn a_careful_hand_is_correct() {
    let mut r = Random(0x5eed_1234);
    let mut failed = Vec::new();
    each_stroke(|c, i, line, data| {
        let centre = bbox(line).expect("points").centre();
        for round in 0..200 {
            let shift = [r.between(-51.0, 51.0), r.between(-51.0, 51.0)];
            let scale = r.between(0.9, 1.1);
            let drawn = by_hand(&moved(line, centre, scale, shift), 12.0, &mut r);
            let v = grade_stroke(&drawn, data, i, &Opts::default());
            if v != StrokeVerdict::Correct {
                failed.push(format!("{c} {i} round {round}: {v:?} scale {scale} shift {shift:?}"));
            }
        }
    });
    assert!(failed.is_empty(), "{} failed:\n{}", failed.len(), failed.join("\n"));
}

#[test]
fn the_largest_allowed_shift_or_size_is_correct() {
    // 51.2 units are 5 percent of the box. The size changes around the centre of the box, as
    // when the whole character is written a little smaller or larger.
    let mut r = Random(77);
    let mut failed = Vec::new();
    each_stroke(|c, i, line, data| {
        let mut cases = Vec::new();
        for dx in [-51.2, 0.0, 51.2] {
            for dy in [-51.2, 0.0, 51.2] {
                cases.push((1.0, [dx, dy]));
            }
        }
        cases.extend([(0.9, [0.0, 0.0]), (1.1, [0.0, 0.0])]);
        for (scale, shift) in cases {
            let drawn = by_hand(&moved(line, ts_ink::CENTRE, scale, shift), 8.0, &mut r);
            let v = grade_stroke(&drawn, data, i, &Opts::default());
            if v != StrokeVerdict::Correct {
                failed.push(format!("{c} {i}: {v:?} scale {scale} shift {shift:?}"));
            }
        }
    });
    assert!(failed.is_empty(), "{} failed:\n{}", failed.len(), failed.join("\n"));
}

#[test]
fn a_reversed_stroke_is_the_wrong_direction() {
    let mut r = Random(4242);
    let mut failed = Vec::new();
    each_stroke(|c, i, line, data| {
        if SAME_BACKWARDS.contains(&(c, i)) {
            return;
        }
        let mut tries = vec![back(line)];
        tries.extend((0..50).map(|_| by_hand(&back(line), 12.0, &mut r)));
        for drawn in tries {
            let v = grade_stroke(&drawn, data, i, &Opts::default());
            if v != StrokeVerdict::WrongDirection {
                failed.push(format!("{c} {i}: {v:?}"));
            }
        }
    });
    assert!(failed.is_empty(), "{} failed:\n{}", failed.len(), failed.join("\n"));
}

#[test]
fn pie_upwards_and_ti_leftwards_are_the_wrong_direction() {
    let pack = pack();
    let o = Opts::default();
    // 大, stroke 2 is 撇, drawn here from the lower left to the top.
    let pie = [[140.0, 45.0], [330.0, 170.0], [430.0, 330.0], [480.0, 560.0], [470.0, 800.0]];
    assert_eq!(grade_stroke(&pie, &pack["大"], 1, &o), StrokeVerdict::WrongDirection);
    // 我, stroke 4 is 提, drawn here from right to left.
    let ti = [[480.0, 330.0], [300.0, 255.0], [100.0, 200.0]];
    assert_eq!(grade_stroke(&ti, &pack["我"], 3, &o), StrokeVerdict::WrongDirection);
}

#[test]
fn every_later_stroke_is_the_wrong_order() {
    let mut r = Random(99);
    let mut failed = Vec::new();
    each_stroke(|c, i, _, data| {
        for (j, later) in data.medians.iter().enumerate().skip(i + 1) {
            for drawn in [later.clone(), by_hand(later, 8.0, &mut r)] {
                let v = grade_stroke(&drawn, data, i, &Opts::default());
                if v != (StrokeVerdict::WrongOrder { matches: j }) {
                    failed.push(format!("{c} expected {i}, drew {j}: {v:?}"));
                }
            }
        }
    });
    assert!(failed.is_empty(), "{} failed:\n{}", failed.len(), failed.join("\n"));
}

#[test]
fn a_neat_but_different_stroke_is_the_wrong_shape() {
    let pack = pack();
    let cases: [(&str, usize, &str, Vec<Pt>); 9] = [
        ("一", 0, "豎 for 橫", vec![[512.0, 750.0], [512.0, 50.0]]),
        ("一", 0, "捺 for 橫", vec![[200.0, 650.0], [820.0, 130.0]]),
        ("一", 0, "橫折 for 橫", vec![[150.0, 480.0], [850.0, 480.0], [840.0, 180.0]]),
        ("小", 0, "豎 for 豎鉤", vec![[520.0, 778.0], [520.0, 30.0]]),
        ("小", 0, "撇 for 豎鉤", vec![[520.0, 778.0], [470.0, 400.0], [300.0, 100.0]]),
        ("馬", 0, "豎鉤 for 豎", vec![[310.0, 816.0], [325.0, 330.0], [200.0, 420.0]]),
        ("心", 1, "橫 for 臥鉤", vec![[300.0, 250.0], [800.0, 250.0]]),
        ("永", 1, "豎 for 橫折鉤", vec![[510.0, 590.0], [490.0, 20.0]]),
        ("人", 1, "橫 for 捺", vec![[450.0, 280.0], [980.0, 290.0]]),
    ];
    for (c, i, name, line) in cases {
        let v = grade_stroke(&resample(&line, 40), &pack[c], i, &Opts::default());
        assert_eq!(v, StrokeVerdict::WrongShape, "{c}: {name}");
    }
}

#[test]
fn dots_accept_small_marks_but_not_long_or_level_ones() {
    let pack = pack();
    let data = &pack["永"];
    let o = Opts::default();
    let grade = |line: &[Pt]| grade_stroke(line, data, 0, &o);
    // A short press, half as long as the model.
    assert_eq!(grade(&[[455.0, 800.0], [525.0, 750.0]]), StrokeVerdict::Correct);
    assert_eq!(grade(&[[525.0, 750.0], [455.0, 800.0]]), StrokeVerdict::WrongDirection);
    // A 提 and a 撇 in the same place.
    assert_eq!(grade(&[[410.0, 740.0], [570.0, 830.0]]), StrokeVerdict::WrongShape);
    assert_eq!(grade(&[[560.0, 840.0], [440.0, 720.0]]), StrokeVerdict::WrongShape);
    // The right direction, but three times as long.
    assert_eq!(grade(&[[280.0, 930.0], [700.0, 630.0]]), StrokeVerdict::WrongShape);
    assert_eq!(grade(&[[490.0, 780.0], [492.0, 778.0]]), StrokeVerdict::WrongShape);
}

#[test]
fn a_whole_character_step_by_step() {
    for (c, data) in &pack() {
        let mut g = CharGrader::new(data.clone(), Opts::default());
        for line in &data.medians {
            assert_eq!(g.stroke(&back(line)), StrokeVerdict::WrongDirection, "{c}");
            assert_eq!(g.stroke(line), StrokeVerdict::Correct, "{c}");
        }
        assert!(g.done());
        assert_eq!(g.mistakes() as usize, data.medians.len());
        assert!(g.marks().iter().all(|m| m.misses == 1 && !m.forced));
    }
}

#[test]
fn a_whole_character_written_freely() {
    let mut r = Random(31);
    for (c, data) in &pack() {
        let n = data.medians.len();
        let neat: Vec<Vec<Pt>> = data.medians.iter().map(|l| by_hand(l, 10.0, &mut r)).collect();
        assert!(grade_character(&neat, data, &Opts::default()).perfect(), "{c}");

        for i in 0..n {
            // One stroke missing.
            let mut less = neat.clone();
            less.remove(i);
            let report = grade_character(&less, data, &Opts::default());
            assert_eq!(report.strokes[i].outcome, Outcome::Missing, "{c} {i}");
            assert_eq!((report.correct(), report.extra.len()), (n - 1, 0), "{c} {i}");

            // One stroke backwards.
            let mut turned = neat.clone();
            turned[i].reverse();
            let report = grade_character(&turned, data, &Opts::default());
            assert_eq!(report.strokes[i].outcome, Outcome::WrongDirection, "{c} {i}");
            assert_eq!(report.correct(), n - 1, "{c} {i}");

            // One stroke drawn first.
            if i > 1 {
                let mut early = neat.clone();
                let stroke = early.remove(i);
                early.insert(0, stroke);
                let report = grade_character(&early, data, &Opts::default());
                assert_eq!(report.strokes[i].outcome, Outcome::WrongOrder, "{c} {i}");
                assert_eq!(report.strokes[i].drawn, Some(0));
                assert_eq!(report.correct(), n - 1, "{c} {i}");
            }
        }

        // An extra stroke, the same as the last one but drawn again.
        let mut more = neat.clone();
        more.push(data.medians[n - 1].clone());
        let report = grade_character(&more, data, &Opts::default());
        assert_eq!((report.correct(), report.extra.len()), (n, 1), "{c}");
        assert!(!report.perfect());
    }
}

#[test]
fn a_badly_shaped_stroke_is_still_paired() {
    let data = &pack()["大"];
    let mut strokes = data.medians.clone();
    // The 捺 of 大 written as a wave.
    strokes[2] = vec![[485.0, 430.0], [760.0, 420.0], [560.0, 120.0], [950.0, 45.0]];
    let report = grade_character(&strokes, data, &Opts::default());
    assert_eq!(report.strokes[2].outcome, Outcome::WrongShape);
    assert_eq!((report.correct(), report.extra.len()), (2, 0));
}

#[test]
fn kinds_of_stroke() {
    use StrokeKind::*;
    let want: [(&str, &[StrokeKind]); 10] = [
        ("必", &[Dot, Hook, Dot, Dot, LeftFalling]),
        ("馬", &[Vertical, Horizontal, Horizontal, Horizontal, Vertical, Hook, Dot, Dot, Dot, Dot]),
        ("永", &[Dot, Hook, Turn, LeftFalling, RightFalling]),
        ("我", &[LeftFalling, Horizontal, Hook, Rising, Hook, Dot, LeftFalling]),
        ("水", &[Hook, Turn, LeftFalling, RightFalling]),
        ("人", &[LeftFalling, RightFalling]),
        ("一", &[Horizontal]),
        ("小", &[Hook, LeftFalling, Dot]),
        ("心", &[Dot, Hook, Dot, Dot]),
        ("大", &[Horizontal, LeftFalling, RightFalling]),
    ];
    let pack = pack();
    for (c, kinds) in want {
        let got: Vec<StrokeKind> = pack[c].medians.iter().map(|m| classify(m)).collect();
        assert_eq!(got, kinds, "{c}");
    }
}

#[test]
fn outlines_parse_and_contain_their_centre_lines() {
    each_stroke(|c, i, line, data| {
        let shape = parse(&data.strokes[i], 1.0).expect("valid outline");
        let inside = resample(line, 50).iter().filter(|p| ts_ink::geom::in_polygons(**p, &shape)).count();
        assert!(inside >= 45, "{c} {i}: {inside} of 50");
    });
}

#[test]
fn brush_ribbons_cover_the_model_line() {
    let style = Style { size: 60.0, thinning: 0.6, smoothing: 0.0, ..Style::default() };
    each_stroke(|c, i, line, _| {
        let dabs = model_dabs(line, classify(line));
        let shape = ribbon(&dabs, &style);
        assert!(shape.iter().flatten().all(|v| v.is_finite()));
        // No holes: without any pressure the line still has a radius of 0.4 * 60 / 2 = 12 units.
        for d in &dabs[1..dabs.len() - 1] {
            for k in 0..8 {
                let (sin, cos) = (k as f32 * 0.785).sin_cos();
                for r in [0.0, 5.0, 10.0] {
                    let p = [d.p[0] + r * cos, d.p[1] + r * sin];
                    assert!(in_polygon(p, &shape), "{c} {i} at {p:?}");
                }
            }
        }
        let around = bbox(&shape).expect("points");
        let core = bbox(line).expect("points");
        assert!(around.width() < core.width() + 110.0 && around.height() < core.height() + 110.0);
    });
}

#[test]
fn raster_scores_rank_characters() {
    let pack = pack();
    let n = 256;
    let view = View { size: n as f32, pad: 12.0 };
    let ink = |data: &StrokeData, shift: f32| {
        let mut m = Mask::new(n);
        for line in &data.medians {
            let line: Vec<Pt> = line.iter().map(|p| [p[0] + shift, p[1]]).collect();
            m.stroke_line(&to_screen(&line, &view), 12.0);
        }
        m
    };
    for (c, data) in &pack {
        let model = Mask::from_strokes(data, n, 12.0);
        assert!(model.count() > 1000);
        assert_eq!(overlap(&model, &model).score, 100);
        let own = overlap(&model, &ink(data, 0.0));
        assert!(own.score >= 88, "{c}: {own:?}");
        assert_eq!(own, overlap(&model, &ink(data, 0.0)));
        assert!(overlap(&model, &ink(data, 120.0)).score < own.score, "{c}");
        for (other, d) in &pack {
            let score = overlap(&model, &ink(d, 0.0)).score;
            assert!(other == c || score + 10 < own.score, "{c} as {other}: {score} {own:?}");
        }
    }
}

#[test]
fn placement_and_prediction_on_real_strokes() {
    each_stroke(|c, i, line, data| {
        for kind in GridKind::ALL {
            let all = place::check(&data.medians, data, kind);
            assert!(all[i].ok, "{c} {i}");
        }
        let middle = resample(line, 3)[1];
        let far = length(line) > 285.0;
        let hit = predict::line(line, data, i, predict::TOLERANCE);
        assert!(hit.ok && hit.score > 0.85, "{c} {i}: {hit:?}");
        assert_eq!(predict::tap(middle, data, i, predict::TOLERANCE).nearest, Some(i));
        for j in 0..i {
            let wrong = predict::line(line, data, j, predict::TOLERANCE);
            assert!(!wrong.ok || !far, "{c}: stroke {i} taken for {j}");
        }
    });
}

#[test]
fn sheets_are_complete_documents() {
    let pack = pack();
    let items: Vec<SheetItem> = CHARS
        .iter()
        .map(|c| SheetItem {
            c: c.to_string(), data: pack[*c].clone(), zy: "ㄇㄚˇ".into(), py: "mǎ".into(), en: "sample".into(), tone: 3
        })
        .collect();
    let sheets = pages(&items, &SheetOpts::default());
    assert!(sheets.len() > 1);
    for (i, svg) in sheets.iter().enumerate() {
        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
        assert!(svg.contains(r#"width="210mm" height="297mm" viewBox="0 0 210 297""#));
        assert!(svg.contains(&format!(">{} / {}<", i + 1, sheets.len())));
        for tag in ["g", "defs", "text", "svg"] {
            let open = svg.matches(&format!("<{tag}>")).count() + svg.matches(&format!("<{tag} ")).count();
            assert_eq!(open, svg.matches(&format!("</{tag}>")).count(), "{tag}");
        }
        // Everything that is used is defined on the same page.
        for part in svg.split("href=\"#").skip(1) {
            let id = part.split('"').next().expect("an id");
            assert!(svg.contains(&format!(r#" id="{id}""#)), "{id}");
        }
        assert!(CHARS.iter().all(|c| !svg.contains(c)));
    }
}
