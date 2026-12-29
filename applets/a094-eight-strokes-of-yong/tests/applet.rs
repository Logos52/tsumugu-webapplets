use a094_eight_strokes_of_yong::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::pad::full;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn along(g: &Glyph, i: usize) -> Vec<Pt> {
    g.median(i).iter().map(|p| full().apply(*p)).collect()
}
fn write_one(h: &mut Host) {
    let pts = match &h.app().quiz {
        Some(q) => along(&q.glyph, q.next()),
        None => along(&h.app().eight, h.app().at()),
    };
    h.draw("pad", &pts);
}
fn wrong(h: &mut Host) {
    h.draw("pad", &[[20.0, 1000.0], [60.0, 1004.0], [110.0, 996.0]]);
}
fn write_rest(h: &mut Host) {
    while h.state() != "complete" {
        write_one(h);
    }
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..9 {
        if n == 1 {
            wrong(h);
            h.click("Show it again");
        }
        if n == 8 {
            h.click("Show the next stroke");
            h.wait(1200.0);
        }
        write_rest(h);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn eight_parts_cover_the_whole_character() {
    let whole = ts_kit::pad::from_files("永").unwrap();
    let g = eight(&whole).unwrap();
    assert_eq!((whole.count(), g.count()), (5, 8));
    let long = |g: &Glyph| (0..g.count()).map(|i| g.length(i)).sum::<f32>();
    assert!((long(&whole) - long(&g)).abs() < 40.0);
    assert!(g.data.strokes.iter().all(|s| s.len() > 30));
}

#[test]
fn every_stroke_is_known_from_the_others() {
    use ts_kit::ink::matcher::{Opts, StrokeVerdict, grade_stroke};
    let g = eight(&ts_kit::pad::from_files("永").unwrap()).unwrap();
    for (i, one) in EIGHT.iter().enumerate() {
        for (k, other) in EIGHT.iter().enumerate() {
            let v = grade_stroke(g.median(i), &g.data, k, &Opts::default());
            assert_eq!(v == StrokeVerdict::Correct, i == k, "{} for {}: {v:?}", one.id, other.id);
        }
    }
}

#[test]
fn the_gray_shape_goes_after_the_first_time_and_comes_back_after_two_misses() {
    let mut h = Host::new();
    h.click("Start");
    assert_eq!((h.state(), h.app().gray()), ("tracing", true));
    write_one(&mut h);
    assert_eq!((h.state(), h.app().gray()), ("alone", false));
    wrong(&mut h);
    assert_eq!((h.state(), h.app().gray()), ("mistake", false));
    wrong(&mut h);
    assert!(h.app().gray());
    write_one(&mut h);
    assert_eq!(h.state(), "complete");
    assert_eq!(h.last().detail.as_ref().unwrap()["mistakes"], 2);
}
